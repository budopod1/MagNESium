#![allow(unused)]

use std::{cell::RefCell, collections::HashSet, env, error::Error, fs, num::NonZeroU32, path::{Path, PathBuf}, rc::Rc, time::{Duration, Instant}};

use rfd::{FileDialog, MessageDialog};
use winit::{application::ApplicationHandler, dpi::{LogicalSize, PhysicalSize}, event::{KeyEvent, WindowEvent}, event_loop::{ActiveEventLoop, ControlFlow::{self, WaitUntil}, EventLoop, OwnedDisplayHandle}, keyboard::{KeyCode, PhysicalKey}, window::{Window, WindowId}};

mod emu;
use crate::emu::*;

struct CropSettings {
    left_crop: usize,
    right_crop: usize,
    top_crop: usize,
    bottom_crop: usize,
}

struct WinitApp {
    context: softbuffer::Context<OwnedDisplayHandle>,
    window: Option<Rc<Window>>,
    surface_state: Option<softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>>,
    next_frame_time: Instant,
    last_state_path: Option<PathBuf>,
    game_state: Option<Box<State>>,
    paused: bool,
    frame_advance_requested: bool,
    last_output: Option<Box<FrameOutput>>,
    crop_settings: CropSettings,
    keysdown: HashSet<KeyCode>,
}

fn map_palette_color(c: u8) -> u32 {
    match c & 0x3F {
        0x00 => 0x626262,
        0x01 => 0x001c95,
        0x02 => 0x1904ac,
        0x03 => 0x42009d,
        0x04 => 0x61006b,
        0x05 => 0x6e0025,
        0x06 => 0x650500,
        0x07 => 0x491e00,
        0x08 => 0x223700,
        0x09 => 0x004900,
        0x0a => 0x004f00,
        0x0b => 0x004816,
        0x0c => 0x00355e,
        0x0d => 0x000000,
        0x0e => 0x000000,
        0x0f => 0x000000,
        0x10 => 0xababab,
        0x11 => 0x0c4edb,
        0x12 => 0x3d2eff,
        0x13 => 0x7115f3,
        0x14 => 0x9b0bb9,
        0x15 => 0xb01262,
        0x16 => 0xa92704,
        0x17 => 0x894600,
        0x18 => 0x576600,
        0x19 => 0x237f00,
        0x1a => 0x008900,
        0x1b => 0x008332,
        0x1c => 0x006d90,
        0x1d => 0x000000,
        0x1e => 0x000000,
        0x1f => 0x000000,
        0x20 => 0xffffff,
        0x21 => 0x57a5ff,
        0x22 => 0x8287ff,
        0x23 => 0xb46dff,
        0x24 => 0xdf60ff,
        0x25 => 0xf863c6,
        0x26 => 0xf8746d,
        0x27 => 0xde9020,
        0x28 => 0xb3ae00,
        0x29 => 0x81c800,
        0x2a => 0x56d522,
        0x2b => 0x3dd36f,
        0x2c => 0x3ec1c8,
        0x2d => 0x4e4e4e,
        0x2e => 0x000000,
        0x2f => 0x000000,
        0x30 => 0xffffff,
        0x31 => 0xbee0ff,
        0x32 => 0xcdd4ff,
        0x33 => 0xe0caff,
        0x34 => 0xf1c4ff,
        0x35 => 0xfcc4ef,
        0x36 => 0xfdcace,
        0x37 => 0xf5d4af,
        0x38 => 0xe6df9c,
        0x39 => 0xd3e99a,
        0x3a => 0xc2efa8,
        0x3b => 0xb7efc4,
        0x3c => 0xb6eae5,
        0x3d => 0xb8b8b8,
        0x3e => 0x000000,
        0x3f => 0x000000,
        _ => unreachable!()
    }
}

impl CropSettings {
    fn get_shown_dims(&self) -> (usize, usize) {
        let show_width = FRAME_WIDTH - self.left_crop - self.right_crop;
        let show_height = FRAME_HEIGHT - self.top_crop - self.bottom_crop;
        return (show_width, show_height);
    }
}

thread_local! {
    static DEFAULT_OUTPUT: RefCell<Option<FrameOutput>> = RefCell::default();
}

fn get_default_output() -> Box<FrameOutput> {
    Box::new(DEFAULT_OUTPUT.with_borrow_mut(|cached| {
        cached.get_or_insert_with(|| {
            let mut output = FrameOutput::default();
            let mut path = env::current_dir().unwrap();
            path.push("welcomescreen.bin");
            let Ok(bytes) = fs::read(path) else {
                return output;
            };
            for (i, out_byte) in output.picture.iter_mut().enumerate() {
                let Some(byte) = bytes.get(i) else {
                    break;
                };
                *out_byte = *byte;
            }
            output
        }).clone()
    }))
}

impl WinitApp {
    fn generate_new_frame(&mut self) {
        if let Some(game_state) = self.game_state.as_mut() {
            let frame_input = FrameInput {
                controller_1: ControllerInput {
                    up: self.keysdown.contains(&KeyCode::KeyW),
                    down: self.keysdown.contains(&KeyCode::KeyS),
                    left: self.keysdown.contains(&KeyCode::KeyA),
                    right: self.keysdown.contains(&KeyCode::KeyD),
                    a: self.keysdown.contains(&KeyCode::Space),
                    b: self.keysdown.contains(&KeyCode::ShiftLeft),
                    select: self.keysdown.contains(&KeyCode::KeyE),
                    start: self.keysdown.contains(&KeyCode::Enter)
                        || self.keysdown.contains(&KeyCode::KeyQ),
                },
                controller_2: ControllerInput::unpressed(),
            };
            let output = game_state.as_mut().to_next_frame(frame_input);
            self.last_output = Option::Some(output);
        } else {
            self.last_output = Option::None;
        }
    }

    fn get_frame_output(&mut self) -> &FrameOutput {
        let now = Instant::now();
        let max_speed = self.keysdown.contains(&KeyCode::KeyZ);
        let wants_new_frame = now > self.next_frame_time || max_speed;
        if (!self.paused && wants_new_frame) || self.frame_advance_requested {
            self.frame_advance_requested = false;
            self.generate_new_frame();
            let frame_duration = Duration::from_secs_f64(1.0 / 60.0);
            self.next_frame_time = now
                .max(self.next_frame_time + frame_duration)
                .min(now + frame_duration);
        }
        self.last_output.get_or_insert_with(|| get_default_output())
    }

    fn redraw(&mut self, size: PhysicalSize<u32>) {
        let frame_output = self.get_frame_output();
        let pic = frame_output.picture;

        let Some(surface) = self.surface_state.as_mut() else {
            eprintln!("RedrawRequested fired before Resumed or after Suspended");
            return;
        };

        surface
            .resize(
                NonZeroU32::new(size.width).unwrap(),
                NonZeroU32::new(size.height).unwrap(),
            )
            .unwrap();

        let mut wrapped_buffer = surface.buffer_mut().unwrap();
        let buf_width = wrapped_buffer.width().get() as usize;
        let buf_height = wrapped_buffer.height().get() as usize;
        let buf: &mut [u32] = &mut wrapped_buffer;

        // fill the background with black
        buf.fill(0);

        let crop = &self.crop_settings;
        let (show_width, show_height) = crop.get_shown_dims();

        let buf_ratio = buf_width as f32 / buf_height as f32;
        let show_ratio = show_width as f32 / show_height as f32;

        let mut start_x = 0;
        let mut start_y = 0;

        let inset_width;
        let inset_height;
        let scale;
        if show_ratio > buf_ratio {
            inset_width = buf_width;
            scale = buf_width as f32 / show_width as f32;
            inset_height = (scale * show_height as f32) as usize;
            start_y = (buf_height - inset_height) / 2;
        } else {
            inset_height = buf_height;
            scale = buf_height as f32 / show_height as f32;
            inset_width = (scale * show_width as f32) as usize;
            start_x = (buf_width - inset_width) / 2;
        }

        let buf_offset = start_x + start_y * buf_width;

        let x_map: Vec<usize> = (0..inset_width)
            .map(|inset_x| (inset_x as f32 / scale) as usize + crop.left_crop)
            .collect();

        for inset_y in 0..inset_height {
            let pic_y = (inset_y as f32 / scale) as usize + crop.top_crop;
            let mut buf_i = inset_y * buf_width + buf_offset;
            for inset_x in 0..inset_width {
                let pic_x = x_map[inset_x];
                let pic_i = pic_x + pic_y * FRAME_WIDTH;
                buf[buf_i] = map_palette_color(pic[pic_i]);
                buf_i += 1;
            }
        }

        wrapped_buffer.present().unwrap();
    }

    fn load_nes_file(&mut self, path: &PathBuf) {
        let cartridge_result = CartridgeInfo::load(Path::new(path));
        let cartridge = match cartridge_result {
            Err(e) => {
                MessageDialog::new()
                    .set_title("Error")
                    .set_description(format!("Could not load file:\n{}", e))
                    .show();
                return;
            },
            Ok(cartridge) => cartridge
        };
        self.game_state = Some(State::initial_from_cartridge(cartridge));
    }

    fn load_mg_file(&mut self, path: &PathBuf) {
        let serialized = match fs::read(path) {
            Ok(data) => data,
            Err(e) => {
                MessageDialog::new()
                    .set_title("Error")
                    .set_description(format!("Could not load file:\n{}", e))
                    .show();
                return;
            }
        };

        let deserialize_result = postcard::from_bytes(&serialized);
        serde_rc::clear_storage();
        let state = match deserialize_result {
            Ok(data) => Box::new(data),
            Err(e) => {
                MessageDialog::new()
                    .set_title("Error")
                    .set_description(format!("Could not load file:\n{}", e))
                    .show();
                return;
            }
        };

        self.game_state = Some(state);
    }

    fn load_state_file(&mut self, path: &PathBuf) {
        let maybe_extension = path.extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase());
        match maybe_extension.as_ref().map(|s| s.as_str()) {
            Some("nes") => self.load_nes_file(&path),
            Some("mg") => self.load_mg_file(&path),
            _ => {
                MessageDialog::new()
                    .set_title("Error")
                    .set_description("Only .nes files can be loaded")
                    .show();
            }
        }
    }

    fn load_state(&mut self) {
        let maybe_path = FileDialog::new()
            .add_filter("iNES or MagNESium", &["nes", "mg"])
            .set_title("Choose an NES ROM or Savestate")
            .set_directory(env::current_dir().unwrap())
            .pick_file();
        let Some(path) = maybe_path else {
            return;
        };
        self.load_state_file(&path);
        self.last_state_path = Some(path);
    }

    fn save_state(&mut self) {
        let Some(state) = self.game_state.as_ref() else {
            return;
        };

        let maybe_path = FileDialog::new()
            .add_filter("MagNESium", &["mg"])
            .set_title("Create Savestate")
            .set_directory(env::current_dir().unwrap())
            .save_file();
        let Some(mut path) = maybe_path else {
            return;
        };
        if path.extension().is_none() {
            path = path.with_extension("mg");
        }

        let serialize_result = postcard::to_allocvec(state);
        serde_rc::clear_storage();
        let serialized = match serialize_result {
            Ok(serialized) => serialized,
            Err(e) => {
                MessageDialog::new()
                    .set_title("Error")
                    .set_description(format!("Could not save file:\n{}", e))
                    .show();
                return;
            }
        };
        
        if let Err(e) = fs::write(&path, serialized) {
            MessageDialog::new()
                .set_title("Error")
                .set_description(format!("Could not save file:\n{}", e))
                .show();
        }

        self.last_state_path = Some(path);
    }

    fn keyboard_input(&mut self, event: KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        if self.keysdown.contains(&KeyCode::ControlLeft) && event.state.is_pressed() {
            match code {
                KeyCode::Space => {
                    self.paused = !self.paused;
                    return; // do not register space as pressed
                },
                KeyCode::KeyO => {
                    self.keysdown.clear();
                    self.load_state();
                    return;
                },
                KeyCode::KeyS => {
                    self.keysdown.clear();
                    self.save_state();
                    return;
                },
                KeyCode::KeyR => {
                    if let Some(path) = self.last_state_path.clone() {
                        self.load_state_file(&path);
                    }
                    return;
                }
                _ => ()
            };
        }
        if event.state.is_pressed() {
            if code == KeyCode::KeyF {
                self.frame_advance_requested = true;
            }
            self.keysdown.insert(code);
        } else {
            self.keysdown.remove(&code);
        }
    }
}

impl ApplicationHandler for WinitApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        debug_assert!(self.window.is_none());
        let window = Rc::new(
            el.create_window(Window::default_attributes()).unwrap()
        );
        
        let (min_width, min_height) = self.crop_settings.get_shown_dims();
        window.set_min_inner_size(Some(
            PhysicalSize::new(min_width as u32, min_height as u32)
        ));

        window.set_title("MagNESium");
        self.window = Some(Rc::clone(&window));
        self.surface_state = Some(
            softbuffer::Surface::new(&self.context, window).unwrap()
        );
    }

    fn window_event(
        &mut self,
        el: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let window = self.window.as_mut().unwrap();

        if window_id != window.id() {
            return;
        }

        match event {
            WindowEvent::RedrawRequested => {
                let size = window.inner_size();
                window.request_redraw();

                self.redraw(size);
            }
            WindowEvent::KeyboardInput { device_id: _, event, is_synthetic: _ } => {
                self.keyboard_input(event);
            }
            WindowEvent::CloseRequested
                => el.exit(),
            _ => ()
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new().unwrap();

    event_loop.set_control_flow(ControlFlow::Poll);

    let context = softbuffer::Context::new(event_loop.owned_display_handle()).unwrap();

    let mut app = WinitApp {
        context,
        window: Option::None,
        surface_state: Option::None,
        next_frame_time: Instant::now(),
        last_state_path: Option::None,
        game_state: Option::None,
        paused: false,
        frame_advance_requested: false,
        last_output: Option::None,
        crop_settings: CropSettings {
            left_crop: 0,
            right_crop: 0,
            top_crop: 8,
            bottom_crop: 8,
        },
        keysdown: HashSet::new(),
    };

    event_loop.run_app(&mut app).unwrap();

    Ok(())
}
