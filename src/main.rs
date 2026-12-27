#![cfg_attr(windows, windows_subsystem = "windows")]

use softbuffer::{Context, Surface};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    env, fs,
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::{Modifiers, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Icon, Window, WindowId},
};

const CONFIG_DIR: &str = ".config";
const CONFIG_FILE: &str = "lumaview.json";

fn config_path() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from(CONFIG_DIR));
    path.push(CONFIG_FILE);
    path
}

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone)]
struct Config {
    last_pictures_folder: Option<PathBuf>,
    default_zoom: f64,
    show_info: bool,
    #[serde(default)]
    show_checkerboard: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            last_pictures_folder: None,
            default_zoom: 1.0,
            show_info: false,
            show_checkerboard: false,
        }
    }
}

fn load_config() -> Config {
    let path = config_path();
    if path.exists()
        && let Ok(content) = fs::read_to_string(&path)
        && let Ok(config) = serde_json::from_str::<Config>(&content)
    {
        return config;
    }
    Config::default()
}

fn save_config(config: &Config) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(content) = serde_json::to_string_pretty(config) {
        let _ = fs::write(&path, content);
    }
}

fn first_image_in_directory(directory: &PathBuf) -> Option<PathBuf> {
    let mut images: Vec<PathBuf> = std::fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && image_io::is_supported_image_path(path))
        .collect();

    images.sort_by_key(|path| path.file_name().map(|name| name.to_ascii_lowercase()));
    images.into_iter().next()
}

mod animation;
mod crop;
mod gallery;
mod image_io;
mod slideshow;
mod input;
#[cfg(target_os = "macos")]
mod macos_open;
mod metadata;
mod renderer;
mod scale;
mod toast;
mod toolbar;
mod trash;
mod triage;
mod updater;
mod view;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum AppEvent {
    OpenPaths(Vec<PathBuf>),
}

static DEBUG_LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);
static DEBUG_STDOUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static APP_CONFIG: once_cell::sync::Lazy<std::sync::Mutex<Config>> =
    once_cell::sync::Lazy::new(|| std::sync::Mutex::new(Config::default()));

fn init_debug_log(enabled: bool, stdout: bool) {
    DEBUG_STDOUT.store(stdout, std::sync::atomic::Ordering::Relaxed);

    if !enabled {
        return;
    }

    let path = match env::current_dir() {
        Ok(dir) => dir.join("lumaview.log"),
        Err(_) => return,
    };

    if let Ok(file) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
    {
        let mut file = file;
        let _ = writeln!(file, "[DEBUG] log file: {}", path.display());
        let _ = file.flush();
        *DEBUG_LOG.lock().unwrap() = Some(file);
    }
}

fn debug_log(message: String) {
    if DEBUG_STDOUT.load(std::sync::atomic::Ordering::Relaxed) {
        println!("{message}");
    }

    if let Some(file) = DEBUG_LOG.lock().unwrap().as_mut() {
        let _ = writeln!(file, "{message}");
        let _ = file.flush();
    }
}

macro_rules! debug_log {
    ($($arg:tt)*) => {
        debug_log(format!($($arg)*))
    };
}

struct App {
    window: Option<&'static Window>,
    surface: Option<Surface<&'static Window, &'static Window>>,
    surface_size: Option<(u32, u32)>,
    image: Option<Arc<image::DynamicImage>>,
    modifiers: Modifiers,
    render_rgba: Option<image::RgbaImage>,
    render_rgba_rotation: i32,
    render_rgba_flip_h: bool,
    render_rgba_flip_v: bool,
    render_scaled: Option<image::RgbaImage>,
    render_scaled_size: Option<(u32, u32)>,
    render_scaled_filter: Option<image::imageops::FilterType>,
    gif_frames: Vec<image::DynamicImage>,
    gif_delays: Vec<Duration>,
    gif_frame_index: usize,
    gif_next_frame: Option<Instant>,
    images: Vec<PathBuf>,
    image_index: usize,
    zoom: f64,
    target_zoom: f64,
    fit_to_window: bool,
    rotation: i32,
    flip_h: bool,
    flip_v: bool,
    pan_x: f64,
    pan_y: f64,
    zoom_anchor: Option<(f64, f64, f64, f64)>,
    dragging: bool,
    cursor_x: f64,
    cursor_y: f64,
    drag_last_x: f64,
    drag_last_y: f64,
    verbose: bool,
    fullscreen: bool,
    always_on_top: bool,
    show_info: bool,
    show_checkerboard: bool,
    gallery_mode: bool,
    gallery_scroll: f64,
    gallery_thumbnails: HashMap<PathBuf, image::RgbaImage>,
    recent_images: Vec<PathBuf>,
    decoded_cache: HashMap<PathBuf, Arc<image::DynamicImage>>,
    decoded_cache_order: VecDeque<PathBuf>,
    preload_tx: mpsc::SyncSender<PathBuf>,
    preload_rx: mpsc::Receiver<(PathBuf, Result<image::DynamicImage, String>)>,
    preload_pending: HashSet<PathBuf>,
    load_error: Option<String>,
    update_rx: Option<mpsc::Receiver<updater::CheckResult>>,
    update_info: Option<updater::UpdateInfo>,
    update_hover: bool,
    update_notice: Option<String>,
    status_notice: Option<String>,
    toast_deadline: Option<Instant>,
    picker_active: bool,
    picker_color: Option<[u8; 3]>,
    crop_active: bool,
    crop_ratio: crop::CropRatio,
    crop_rect: Option<(u32, u32, u32, u32)>,
    crop_drag: Option<crop::CropDrag>,
    arrow_active: bool,
    draw_tool: toolbar::DrawTool,
    arrows: Vec<crop::Arrow>,
    selected_arrow: Option<usize>,
    arrow_drag: Option<crop::ArrowDrag>,
    rects: Vec<crop::Rect>,
    selected_rect: Option<usize>,
    rect_drag: Option<crop::RectDrag>,
    triage_undo: Vec<triage::TrashedEntry>,
    toolbar_hover: Option<toolbar::ToolbarAction>,
    sub_toolbar_hover: Option<toolbar::DrawTool>,
    slideshow_active: bool,
    slideshow_next: Option<Instant>,
    toolbar_visible: bool,
    last_cursor_move: Option<Instant>,
    crossfade: Option<renderer::Crossfade>,
    #[cfg(target_os = "macos")]
    startup_folder: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    startup_deadline: Option<Instant>,
}

impl App {
    fn new() -> Self {
        let (preload_tx, preload_jobs) = mpsc::sync_channel::<PathBuf>(2);
        let (preload_results, preload_rx) =
            mpsc::channel::<(PathBuf, Result<image::DynamicImage, String>)>();
        std::thread::spawn(move || {
            while let Ok(path) = preload_jobs.recv() {
                let result = image_io::decode_image_file(&path);
                let _ = preload_results.send((path, result));
            }
        });

        Self {
            window: None,
            surface: None,
            surface_size: None,
            image: None,
            modifiers: Modifiers::default(),
            render_rgba: None,
            render_rgba_rotation: 0,
            render_rgba_flip_h: false,
            render_rgba_flip_v: false,
            render_scaled: None,
            render_scaled_size: None,
            render_scaled_filter: None,
            gif_frames: Vec::new(),
            gif_delays: Vec::new(),
            gif_frame_index: 0,
            gif_next_frame: None,
            images: Vec::new(),
            image_index: 0,
            zoom: 1.0,
            target_zoom: 1.0,
            fit_to_window: true,
            rotation: 0,
            flip_h: false,
            flip_v: false,
            pan_x: 0.0,
            pan_y: 0.0,
            zoom_anchor: None,
            dragging: false,
            cursor_x: 0.0,
            cursor_y: 0.0,
            drag_last_x: 0.0,
            drag_last_y: 0.0,
            verbose: false,
            fullscreen: false,
            always_on_top: false,
            show_info: false,
            show_checkerboard: false,
            gallery_mode: false,
            gallery_scroll: 0.0,
            gallery_thumbnails: HashMap::new(),
            recent_images: Vec::new(),
            decoded_cache: HashMap::new(),
            decoded_cache_order: VecDeque::new(),
            preload_tx,
            preload_rx,
            preload_pending: HashSet::new(),
            load_error: None,
            update_rx: None,
            update_info: None,
            update_hover: false,
            update_notice: None,
            status_notice: None,
            toast_deadline: None,
            picker_active: false,
            picker_color: None,
            crop_active: false,
            crop_ratio: crop::CropRatio::Free,
            crop_rect: None,
            crop_drag: None,
            arrow_active: false,
            draw_tool: toolbar::DrawTool::Arrow,
            arrows: Vec::new(),
            selected_arrow: None,
            arrow_drag: None,
            rects: Vec::new(),
            selected_rect: None,
            rect_drag: None,
            triage_undo: Vec::new(),
            toolbar_hover: None,
            sub_toolbar_hover: None,
            slideshow_active: false,
            slideshow_next: None,
            toolbar_visible: true,
            last_cursor_move: None,
            crossfade: None,
            #[cfg(target_os = "macos")]
            startup_folder: None,
            #[cfg(target_os = "macos")]
            startup_deadline: None,
        }
    }

    fn load_window_icon() -> Option<Icon> {
        let image = image::load_from_memory(include_bytes!("../assets/icon.png"))
            .ok()?
            .into_rgba8();
        let (width, height) = image.dimensions();
        Icon::from_rgba(image.into_raw(), width, height).ok()
    }

    fn set_window_title(&self, base: &str) {
        let Some(window) = self.window else {
            return;
        };

        let mut title = if self.always_on_top {
            format!("[Top] {base}")
        } else {
            base.to_string()
        };
        if let Some(notice) = &self.update_notice {
            title.push_str(" - ");
            title.push_str(notice);
        }
        window.set_title(&title);
    }

    pub(crate) fn update_window_title(&self) {
        if self.window.is_none() {
            return;
        }

        if let Some(error) = &self.load_error {
            self.set_window_title(&format!("{error} - LumaView"));
            return;
        }

        if !self.show_info {
            self.set_window_title("LumaView");
            return;
        }

        let Some(path) = self.images.get(self.image_index) else {
            self.set_window_title("LumaView");
            return;
        };

        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown");

        let Some(image) = self.image.as_ref() else {
            self.set_window_title(&format!("LumaView | {name}"));
            return;
        };

        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("?")
            .to_uppercase();

        let size = std::fs::metadata(path)
            .map(|metadata| {
                let bytes = metadata.len();
                if bytes < 1024 {
                    format!("{bytes} B")
                } else if bytes < 1024 * 1024 {
                    format!("{:.1} KB", bytes as f64 / 1024.0)
                } else {
                    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                }
            })
            .unwrap_or_else(|_| "?".to_string());

        let position = if self.images.is_empty() {
            String::new()
        } else {
            format!(" | {} / {}", self.image_index + 1, self.images.len())
        };

        self.set_window_title(&format!(
            "{name} | {}x{} | {format} | {size}{position} - LumaView",
            image.width(),
            image.height()
        ));
    }

    fn save_config(&self) {
        let last_pictures_folder = self
            .images
            .get(self.image_index)
            .and_then(|path| path.parent())
            .map(PathBuf::from);
        let config = Config {
            last_pictures_folder,
            default_zoom: self.target_zoom,
            show_info: self.show_info,
            show_checkerboard: self.show_checkerboard,
        };

        save_config(&config);
        *APP_CONFIG.lock().unwrap() = config;
    }

    fn open_path(&mut self, path: &str) {
        #[cfg(target_os = "macos")]
        {
            self.startup_folder = None;
            self.startup_deadline = None;
        }

        let path_obj = std::path::Path::new(path);
        if path_obj.is_dir() {
            self.gallery_mode = false;
            self.build_gallery(path);
            if let Some(first) = self.images.first().cloned() {
                self.image_index = 0;
                self.load_image(first.to_string_lossy().as_ref());
            }
        } else {
            self.gallery_mode = false;
            self.build_gallery(path);
            self.image_index = self
                .images
                .iter()
                .position(|image| image == path_obj)
                .unwrap_or(0);
            self.load_image(path);
        }

        self.zoom = 1.0;
        self.target_zoom = 1.0;
        self.fit_to_window = true;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.zoom_anchor = None;

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::OpenPaths(paths) => {
                if let Some(path) = paths.into_iter().find(|path| path.exists()) {
                    let path = path.to_string_lossy().into_owned();
                    debug_log!("[DEBUG] opening file from OS: {}", path);
                    self.open_path(&path);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.poll_preloads();
        self.poll_update();

        // Auto-dismiss the toast and schedule one redraw when it expires.
        let now = Instant::now();
        let mut toast_deadline = None;
        if let Some(deadline) = self.toast_deadline {
            if now >= deadline {
                self.clear_toast();
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            } else {
                toast_deadline = Some(deadline);
            }
        }

        #[allow(unused_mut)]
        let mut startup_deadline = None;
        #[cfg(target_os = "macos")]
        if let Some(deadline) = self.startup_deadline {
            if now >= deadline {
                self.startup_deadline = None;
                if let Some(folder) = self.startup_folder.take() {
                    if self.verbose {
                        debug_log!("[DEBUG] startup folder: {}", folder.display());
                    }
                    if let Some(path) = first_image_in_directory(&folder) {
                        let path = path.to_string_lossy().into_owned();
                        self.build_gallery(&path);
                        self.load_image(&path);
                        self.update_window_title();
                        if let Some(window) = self.window {
                            window.request_redraw();
                        }
                    }
                }
            } else {
                startup_deadline = Some(deadline);
            }
        }

        const ZOOM_EPSILON: f64 = 0.001;
        const ZOOM_SMOOTHING: f64 = 0.28;

        if (self.zoom - self.target_zoom).abs() > ZOOM_EPSILON {
            self.zoom += (self.target_zoom - self.zoom) * ZOOM_SMOOTHING;
            self.update_zoom_anchor();

            if let Some(window) = self.window {
                window.request_redraw();
            }

            let mut wake = now + Duration::from_millis(16);
            if let Some(deadline) = toast_deadline {
                wake = wake.min(deadline);
            }
            if let Some(deadline) = startup_deadline {
                wake = wake.min(deadline);
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
            return;
        }

        self.zoom = self.target_zoom;
        self.update_zoom_anchor();
        self.zoom_anchor = None;

        // Slideshow auto-advance to the next image.
        self.update_slideshow();

        // Auto-hide toolbar during slideshow when mouse is idle for 2 seconds.
        if self.slideshow_active && self.toolbar_visible {
            if let Some(last_move) = self.last_cursor_move
                && last_move.elapsed() >= std::time::Duration::from_secs(2)
            {
                self.toolbar_visible = false;
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
        }

        let mut wake = toast_deadline;
        if let Some(deadline) = startup_deadline {
            wake = Some(wake.map_or(deadline, |current| current.min(deadline)));
        }

        // Keep redrawing at ~60fps while a crossfade transition is running.
        if self
            .crossfade
            .as_ref()
            .is_some_and(|crossfade| crossfade.is_finished(now))
        {
            self.crossfade = None;
            if let Some(window) = self.window {
                window.request_redraw();
            }
        } else if let Some(crossfade) = self.crossfade.as_mut() {
            if crossfade.wants_frame(now)
                && let Some(window) = self.window
            {
                window.request_redraw();
            }
            let deadline = crossfade.next_frame_deadline();
            wake = Some(wake.map_or(deadline, |current| current.min(deadline)));
        }

        // Slideshow deadline: wake up so the next image can advance on time.
        if let Some(deadline) = self.slideshow_next {
            if self.verbose {
                debug_log!("[DEBUG] about_to_wait: slideshow_next in {}ms",
                    deadline.saturating_duration_since(now).as_millis());
            }
            wake = Some(wake.map_or(deadline, |d| d.min(deadline)));
        }

        // GIF animation: always schedule a wake-up at the next frame deadline so
        // the animation keeps running even when no other events occur.
        if self.gif_frames.len() > 1
            && let Some(next_frame) = self.gif_next_frame
        {
            if self.verbose {
                debug_log!("[DEBUG] about_to_wait: gif_next_frame in {}ms",
                    next_frame.saturating_duration_since(now).as_millis());
            }
            wake = Some(wake.map_or(next_frame, |deadline| deadline.min(next_frame)));
        }

        if self.verbose {
            match wake {
                Some(d) => {
                    let ms = d.saturating_duration_since(now).as_millis();
                    debug_log!("[DEBUG] about_to_wait: set_control_flow(WaitUntil, in {ms}ms)");
                }
                None => debug_log!("[DEBUG] about_to_wait: set_control_flow(Wait)"),
            }
        }

        if let Some(deadline) = wake {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window = Box::leak(Box::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("LumaView")
                        .with_inner_size(winit::dpi::LogicalSize::new(1200.0, 800.0))
                        .with_window_icon(Self::load_window_icon()),
                )
                .expect("failed to create window"),
        ));

        let window_ref: &'static Window = &*window;

        let context = Context::new(window_ref).expect("failed to create softbuffer context");

        let surface =
            Surface::new(&context, window_ref).expect("failed to create softbuffer surface");

        self.window = Some(window_ref);
        self.surface = Some(surface);
        self.update_window_title();

        #[cfg(target_os = "macos")]
        if self.startup_folder.is_some() {
            self.startup_deadline = Some(Instant::now() + Duration::from_millis(150));
        }

        window.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.save_config();
                event_loop.exit();
            }

            WindowEvent::RedrawRequested => {
                self.render();
            }

            WindowEvent::Resized(_) => {
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }

            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_key(event_loop, &event);
            }

            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
            }

            WindowEvent::DroppedFile(path) => {
                let path_str = path.to_str();
                if let Some(path) = path_str {
                    debug_log!("[DEBUG] dropped file: {}", path);
                    self.open_path(path);
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                let scale_factor = self
                    .window
                    .map(|window| window.scale_factor())
                    .unwrap_or(1.0);
                let x = position.x / scale_factor;
                let y = position.y / scale_factor;

                if self.slideshow_active && !self.toolbar_visible {
                    self.toolbar_visible = true;
                    if let Some(window) = self.window {
                        window.request_redraw();
                    }
                }
                self.last_cursor_move = Some(Instant::now());

                if self.dragging && !self.gallery_mode {
                    self.pan_x += x - self.drag_last_x;
                    self.pan_y += y - self.drag_last_y;
                    self.drag_last_x = x;
                    self.drag_last_y = y;

                    if let Some(window) = self.window {
                        window.request_redraw();
                    }
                }

                self.cursor_x = x;
                self.cursor_y = y;

                if self.arrow_drag.is_some() || self.rect_drag.is_some() {
                    self.update_arrow_drag();
                    if let Some(window) = self.window {
                        window.request_redraw();
                    }
                } else if self.crop_drag.is_some() {
                    self.update_crop_drag();
                    if let Some(window) = self.window {
                        window.request_redraw();
                    }
                } else if self.crop_active {
                    self.update_crop_cursor_icon();
                } else if self.arrow_active {
                    self.update_arrow_cursor_icon();
                }

                if self.picker_active && !self.gallery_mode {
                    self.update_picker_sample();
                }

                self.update_toolbar_hover();
                self.update_update_hover();
            }

            WindowEvent::MouseInput { state, button, .. } => {
                if button == winit::event::MouseButton::Left {
                    if state == winit::event::ElementState::Pressed
                        && self.update_icon_at(self.cursor_x, self.cursor_y)
                    {
                        self.apply_update(event_loop);
                        return;
                    }

                    if self.gallery_mode {
                        if state == winit::event::ElementState::Pressed
                            && let Some(index) = self.gallery_index_at(self.cursor_x, self.cursor_y)
                        {
                            self.open_gallery_index(index);
                        }
                        return;
                    }

                    if state == winit::event::ElementState::Pressed
                        && let Some(action) = self.toolbar_action_at(self.cursor_x, self.cursor_y)
                    {
                        self.trigger_toolbar_action(action);
                        return;
                    }

                    if state == winit::event::ElementState::Pressed
                        && let Some(tool) = self.sub_toolbar_action_at(self.cursor_x, self.cursor_y)
                    {
                        self.select_draw_tool(tool);
                        return;
                    }

                    if self.picker_active {
                        self.update_picker_sample();
                        if state == winit::event::ElementState::Pressed {
                            self.copy_picker_color();
                        }
                        return;
                    }

                    if self.crop_active {
                        match state {
                            winit::event::ElementState::Pressed => self.start_crop_drag(),
                            winit::event::ElementState::Released => self.finish_crop_drag(),
                        }
                        return;
                    }

                    if self.arrow_active {
                        match state {
                            winit::event::ElementState::Pressed => self.start_arrow_drag(),
                            winit::event::ElementState::Released => self.finish_arrow_drag(),
                        }
                        return;
                    }

                    match state {
                        winit::event::ElementState::Pressed => {
                            self.dragging = true;
                            self.zoom_anchor = None;
                            self.drag_last_x = self.cursor_x;
                            self.drag_last_y = self.cursor_y;
                        }
                        winit::event::ElementState::Released => {
                            self.dragging = false;
                        }
                    }
                }
            }

            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y as f64,
                    winit::event::MouseScrollDelta::PixelDelta(position) => position.y / 40.0,
                };

                if amount != 0.0 {
                    if self.gallery_mode {
                        self.scroll_gallery(-amount);
                    } else {
                        self.zoom_at_cursor(1.1_f64.powf(amount));
                    }
                }
            }

            _ => {}
        }
    }
}

fn main() {
    let mut verbose = false;
    let mut stdout_log = false;
    let mut image_path: Option<String> = None;

    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-v" | "--verbose" => verbose = true,
            "-vv" => {
                verbose = true;
                stdout_log = true;
            }
            _ if arg.starts_with("-psn_") => {}
            _ if image_path.is_none() => image_path = Some(arg),
            _ => {
                debug_log!("error: unexpected argument: {arg}");
                std::process::exit(2);
            }
        }
    }

    if verbose {
        init_debug_log(true, stdout_log);
        debug_log!("[DEBUG] verbose logging enabled");
        debug_log!("[DEBUG] image path: {:?}", image_path);
    }

    // Load config
    let config = load_config();
    *APP_CONFIG.lock().unwrap() = config.clone();

    #[cfg(target_os = "macos")]
    let mut startup_folder: Option<PathBuf> = None;
    if image_path.is_none() {
        let home = env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from);
        let pictures = config
            .last_pictures_folder
            .filter(|path| path.is_dir())
            .or_else(|| home.map(|home| home.join("Pictures")));

        if let Some(pictures) = pictures {
            if verbose {
                debug_log!("[DEBUG] startup folder: {}", pictures.display());
            }

            #[cfg(target_os = "macos")]
            {
                // Defer scanning until the event loop has processed any open-file
                // Apple Event, so "Open With" does not block on the last folder.
                startup_folder = Some(pictures);
            }

            #[cfg(not(target_os = "macos"))]
            {
                image_path = first_image_in_directory(&pictures)
                    .map(|path| path.to_string_lossy().into_owned());
            }
        }
    }

    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .expect("failed to create event loop");
    #[cfg(target_os = "macos")]
    macos_open::install(event_loop.create_proxy());
    let mut app = App::new();
    app.verbose = verbose;
    app.show_info = config.show_info;
    app.show_checkerboard = config.show_checkerboard;
    app.zoom = config.default_zoom.clamp(0.05, 20.0);
    app.target_zoom = app.zoom;
    app.fit_to_window = (app.target_zoom - 1.0).abs() < f64::EPSILON;
    #[cfg(target_os = "macos")]
    {
        app.startup_folder = startup_folder;
    }

    if let Some(path) = image_path {
        app.build_gallery(&path);
        app.load_image(&path);
    }

    app.start_update_check();

    event_loop.run_app(&mut app).expect("event loop failed");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lumaview_test_{}_{}_{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn first_image_filters_and_sorts_case_insensitively() {
        let dir = unique_dir("listing");
        std::fs::write(dir.join("b.PNG"), b"x").unwrap();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        std::fs::write(dir.join("z.gif"), b"x").unwrap();

        let first = first_image_in_directory(&dir).expect("image found");
        assert_eq!(first.file_name().unwrap().to_str().unwrap(), "a.jpg");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_image_accepts_new_formats() {
        let dir = unique_dir("new_formats");
        std::fs::write(dir.join("photo.heic"), b"x").unwrap();
        let first = first_image_in_directory(&dir).expect("new format found");
        assert_eq!(first.file_name().unwrap().to_str().unwrap(), "photo.heic");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gallery_lists_new_formats() {
        let dir = unique_dir("gallery_new_formats");
        for name in ["a.svg", "b.avif", "c.heic", "d.tiff"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let target = dir.join("b.avif");
        let mut app = App::new();
        app.build_gallery(target.to_str().unwrap());
        let names: Vec<_> = app
            .images
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["a.svg", "b.avif", "c.heic", "d.tiff"]);
        assert_eq!(app.image_index, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_image_returns_none_for_directory_without_images() {
        let dir = unique_dir("empty");
        std::fs::write(dir.join("readme.md"), b"x").unwrap();
        assert!(first_image_in_directory(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_image_sets_error_instead_of_panicking() {
        let dir = unique_dir("corrupt");
        let path = dir.join("broken.png");
        std::fs::write(&path, b"not a png at all").unwrap();

        let mut app = App::new();
        app.load_image(path.to_str().unwrap());

        assert!(app.image.is_none());
        assert!(app.load_error.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
