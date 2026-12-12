#![allow(clippy::missing_transmute_annotations, clippy::useless_transmute)]

use std::cell::RefCell;
#[cfg(not(target_os = "macos"))]
use std::ffi::c_char;
use std::ffi::{c_int, c_uint, c_void};
use std::sync::OnceLock;

pub const TEXTURE_2D: c_uint = 0x0DE1;
const RGBA: c_uint = 0x1908;
const RGBA32F: c_int = 0x8814;
const FLOAT: c_uint = 0x1406;
const FRAMEBUFFER: c_uint = 0x8D40;
const COLOR_ATTACHMENT0: c_uint = 0x8CE0;
const FRAMEBUFFER_COMPLETE: c_uint = 0x8CD5;
const TEXTURE_MIN_FILTER: c_uint = 0x2801;
const TEXTURE_MAG_FILTER: c_uint = 0x2800;
const TEXTURE_WRAP_S: c_uint = 0x2802;
const TEXTURE_WRAP_T: c_uint = 0x2803;
const LINEAR: c_int = 0x2601;
const CLAMP_TO_EDGE: c_int = 0x812F;
const PACK_ALIGNMENT: c_uint = 0x0D05;
const UNPACK_ALIGNMENT: c_uint = 0x0CF5;
const COLOR_BUFFER_BIT: c_uint = 0x4000;

type Proc = unsafe extern "system" fn();

#[allow(non_snake_case)]
pub struct Gl {
    GenTextures: unsafe extern "system" fn(c_int, *mut c_uint),
    DeleteTextures: unsafe extern "system" fn(c_int, *const c_uint),
    BindTexture: unsafe extern "system" fn(c_uint, c_uint),
    TexImage2D: unsafe extern "system" fn(c_uint, c_int, c_int, c_int, c_int, c_int, c_uint, c_uint, *const c_void),
    TexParameteri: unsafe extern "system" fn(c_uint, c_uint, c_int),
    PixelStorei: unsafe extern "system" fn(c_uint, c_int),
    Viewport: unsafe extern "system" fn(c_int, c_int, c_int, c_int),
    ReadPixels: unsafe extern "system" fn(c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void),
    Finish: unsafe extern "system" fn(),
    ClearColor: unsafe extern "system" fn(f32, f32, f32, f32),
    Clear: unsafe extern "system" fn(c_uint),
    GenFramebuffers: unsafe extern "system" fn(c_int, *mut c_uint),
    DeleteFramebuffers: unsafe extern "system" fn(c_int, *const c_uint),
    BindFramebuffer: unsafe extern "system" fn(c_uint, c_uint),
    FramebufferTexture2D: unsafe extern "system" fn(c_uint, c_uint, c_uint, c_uint, c_int),
    CheckFramebufferStatus: unsafe extern "system" fn(c_uint) -> c_uint,
}

impl Gl {
    fn load(get: &dyn Fn(&str) -> Option<Proc>) -> Option<Gl> {
        macro_rules! f {
            ($n:expr) => {
                unsafe { std::mem::transmute::<Proc, _>(get($n)?) }
            };
        }
        let fb = |a: &str, b: &str| get(a).or_else(|| get(b));
        macro_rules! g {
            ($a:expr, $b:expr) => {
                unsafe { std::mem::transmute::<Proc, _>(fb($a, $b)?) }
            };
        }
        Some(Gl {
            GenTextures: f!("glGenTextures"),
            DeleteTextures: f!("glDeleteTextures"),
            BindTexture: f!("glBindTexture"),
            TexImage2D: f!("glTexImage2D"),
            TexParameteri: f!("glTexParameteri"),
            PixelStorei: f!("glPixelStorei"),
            Viewport: f!("glViewport"),
            ReadPixels: f!("glReadPixels"),
            Finish: f!("glFinish"),
            ClearColor: f!("glClearColor"),
            Clear: f!("glClear"),
            GenFramebuffers: g!("glGenFramebuffers", "glGenFramebuffersEXT"),
            DeleteFramebuffers: g!("glDeleteFramebuffers", "glDeleteFramebuffersEXT"),
            BindFramebuffer: g!("glBindFramebuffer", "glBindFramebufferEXT"),
            FramebufferTexture2D: g!("glFramebufferTexture2D", "glFramebufferTexture2DEXT"),
            CheckFramebufferStatus: g!("glCheckFramebufferStatus", "glCheckFramebufferStatusEXT"),
        })
    }

    pub fn upload(&self, w: usize, h: usize, top_down: &[f32]) -> c_uint {
        let mut rows = vec![0f32; w * h * 4];
        for y in 0..h {
            let s = &top_down[(h - 1 - y) * w * 4..(h - y) * w * 4];
            rows[y * w * 4..(y + 1) * w * 4].copy_from_slice(s);
        }
        let mut t = 0;
        unsafe {
            (self.GenTextures)(1, &mut t);
            (self.BindTexture)(TEXTURE_2D, t);
            for (k, v) in [(TEXTURE_MIN_FILTER, LINEAR), (TEXTURE_MAG_FILTER, LINEAR), (TEXTURE_WRAP_S, CLAMP_TO_EDGE), (TEXTURE_WRAP_T, CLAMP_TO_EDGE)] {
                (self.TexParameteri)(TEXTURE_2D, k, v);
            }
            (self.PixelStorei)(UNPACK_ALIGNMENT, 4);
            (self.TexImage2D)(TEXTURE_2D, 0, RGBA32F, w as c_int, h as c_int, 0, RGBA, FLOAT, rows.as_ptr() as *const c_void);
            (self.BindTexture)(TEXTURE_2D, 0);
        }
        t
    }

    pub fn delete(&self, tex: c_uint) {
        unsafe { (self.DeleteTextures)(1, &tex) };
    }

    pub fn target(&self, w: usize, h: usize) -> Option<(c_uint, c_uint)> {
        let mut t = 0;
        let mut f = 0;
        unsafe {
            (self.GenTextures)(1, &mut t);
            (self.BindTexture)(TEXTURE_2D, t);
            (self.TexParameteri)(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
            (self.TexParameteri)(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
            (self.TexImage2D)(TEXTURE_2D, 0, RGBA32F, w as c_int, h as c_int, 0, RGBA, FLOAT, std::ptr::null());
            (self.BindTexture)(TEXTURE_2D, 0);
            (self.GenFramebuffers)(1, &mut f);
            (self.BindFramebuffer)(FRAMEBUFFER, f);
            (self.FramebufferTexture2D)(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, t, 0);
            if (self.CheckFramebufferStatus)(FRAMEBUFFER) != FRAMEBUFFER_COMPLETE {
                (self.BindFramebuffer)(FRAMEBUFFER, 0);
                (self.DeleteFramebuffers)(1, &f);
                (self.DeleteTextures)(1, &t);
                return None;
            }
            (self.Viewport)(0, 0, w as c_int, h as c_int);
            (self.ClearColor)(0.0, 0.0, 0.0, 0.0);
            (self.Clear)(COLOR_BUFFER_BIT);
        }
        Some((f, t))
    }

    pub fn finish_target(&self, fbo: c_uint, tex: c_uint, w: usize, h: usize, top_down: &mut [f32]) {
        let mut rows = vec![0f32; w * h * 4];
        unsafe {
            (self.Finish)();
            (self.BindFramebuffer)(FRAMEBUFFER, fbo);
            (self.PixelStorei)(PACK_ALIGNMENT, 4);
            (self.ReadPixels)(0, 0, w as c_int, h as c_int, RGBA, FLOAT, rows.as_mut_ptr() as *mut c_void);
            (self.BindFramebuffer)(FRAMEBUFFER, 0);
            (self.DeleteFramebuffers)(1, &fbo);
            (self.DeleteTextures)(1, &tex);
        }
        for y in 0..h {
            top_down[(h - 1 - y) * w * 4..(h - y) * w * 4].copy_from_slice(&rows[y * w * 4..(y + 1) * w * 4]);
        }
    }

    pub fn rebind(&self, fbo: c_uint, w: usize, h: usize) {
        unsafe {
            (self.BindFramebuffer)(FRAMEBUFFER, fbo);
            (self.Viewport)(0, 0, w as c_int, h as c_int);
        }
    }
}

struct Ctx {
    gl: Gl,
    id: u64,
    _keep: Vec<libloading::Library>,
}

thread_local! {
    static CTX: RefCell<Option<Result<Ctx, String>>> = const { RefCell::new(None) };
}

fn next_id() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub fn with<R>(f: impl FnOnce(&Gl, u64) -> R) -> Result<R, String> {
    CTX.with(|c| {
        if c.borrow().is_none() {
            let made = unsafe { make() };
            *c.borrow_mut() = Some(made);
        }
        match c.borrow().as_ref() {
            Some(Ok(ctx)) => Ok(f(&ctx.gl, ctx.id)),
            Some(Err(e)) => Err(e.clone()),
            None => Err("no OpenGL context".into()),
        }
    })
}

pub fn available() -> bool {
    static A: OnceLock<bool> = OnceLock::new();
    *A.get_or_init(|| {
        if std::env::var_os("FORMVFX_NO_OFX_OPENGL").is_some() {
            return false;
        }
        std::thread::spawn(|| with(|_, _| ()).is_ok()).join().unwrap_or(false)
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
unsafe fn make() -> Result<Ctx, String> {
    type GetProc = unsafe extern "C" fn(*const c_char) -> Option<Proc>;
    let egl = unsafe { libloading::Library::new("libEGL.so.1") }.map_err(|e| format!("no EGL: {e}"))?;
    let sym = |n: &[u8]| unsafe { egl.get::<*const c_void>(n) }.ok().map(|s| *s).filter(|p| !p.is_null());
    let get_proc: GetProc = unsafe { std::mem::transmute(sym(b"eglGetProcAddress\0").ok_or("no eglGetProcAddress")?) };
    let get_display: unsafe extern "C" fn(*mut c_void) -> *mut c_void = unsafe { std::mem::transmute(sym(b"eglGetDisplay\0").ok_or("no eglGetDisplay")?) };
    let initialize: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_uint = unsafe { std::mem::transmute(sym(b"eglInitialize\0").ok_or("no eglInitialize")?) };
    let bind_api: unsafe extern "C" fn(c_uint) -> c_uint = unsafe { std::mem::transmute(sym(b"eglBindAPI\0").ok_or("no eglBindAPI")?) };
    let choose: unsafe extern "C" fn(*mut c_void, *const c_int, *mut *mut c_void, c_int, *mut c_int) -> c_uint = unsafe { std::mem::transmute(sym(b"eglChooseConfig\0").ok_or("no eglChooseConfig")?) };
    let create: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const c_int) -> *mut c_void = unsafe { std::mem::transmute(sym(b"eglCreateContext\0").ok_or("no eglCreateContext")?) };
    let pbuffer: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_int) -> *mut c_void = unsafe { std::mem::transmute(sym(b"eglCreatePbufferSurface\0").ok_or("no eglCreatePbufferSurface")?) };
    let make_current: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> c_uint = unsafe { std::mem::transmute(sym(b"eglMakeCurrent\0").ok_or("no eglMakeCurrent")?) };
    const NONE: c_int = 0x3038;
    let try_display = |dpy: *mut c_void, surfaceless: bool| -> Option<()> {
        if dpy.is_null() || unsafe { initialize(dpy, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            return None;
        }
        if unsafe { bind_api(0x30A2) } == 0 {
            return None;
        }
        let attrs: Vec<c_int> = if surfaceless { vec![0x3040, 0x0008, NONE] } else { vec![0x3033, 0x0001, 0x3040, 0x0008, NONE] };
        let mut cfg = std::ptr::null_mut();
        let mut n = 0;
        if unsafe { choose(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n) } == 0 || n < 1 {
            if !surfaceless {
                return None;
            }
            cfg = std::ptr::null_mut();
        }
        let ctx = unsafe { create(dpy, cfg, std::ptr::null_mut(), [NONE].as_ptr()) };
        if ctx.is_null() {
            return None;
        }
        let surf = if surfaceless { std::ptr::null_mut() } else { unsafe { pbuffer(dpy, cfg, [0x3057, 16, 0x3056, 16, NONE].as_ptr()) } };
        (unsafe { make_current(dpy, surf, surf, ctx) } != 0).then_some(())
    };
    let platform: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> *mut c_void> = unsafe { get_proc(c"eglGetPlatformDisplayEXT".as_ptr()) }.map(|p| unsafe { std::mem::transmute(p) });
    let ok = platform.and_then(|gp| try_display(unsafe { gp(0x31DD, std::ptr::null_mut(), std::ptr::null()) }, true)).or_else(|| try_display(unsafe { get_display(std::ptr::null_mut()) }, false));
    ok.ok_or("EGL could not make an offscreen OpenGL context")?;
    let gl = Gl::load(&|n: &str| {
        let c = std::ffi::CString::new(n).ok()?;
        unsafe { get_proc(c.as_ptr()) }
    })
    .ok_or("the OpenGL driver lacks framebuffer objects")?;
    Ok(Ctx { gl, id: next_id(), _keep: vec![egl] })
}

#[cfg(target_os = "macos")]
unsafe fn make() -> Result<Ctx, String> {
    let lib = unsafe { libloading::Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL") }.map_err(|e| format!("no OpenGL framework: {e}"))?;
    let sym = |n: &[u8]| unsafe { lib.get::<*const c_void>(n) }.ok().map(|s| *s).filter(|p| !p.is_null());
    let choose: unsafe extern "C" fn(*const c_int, *mut *mut c_void, *mut c_int) -> c_int = unsafe { std::mem::transmute(sym(b"CGLChoosePixelFormat\0").ok_or("no CGLChoosePixelFormat")?) };
    let create: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int = unsafe { std::mem::transmute(sym(b"CGLCreateContext\0").ok_or("no CGLCreateContext")?) };
    let set_current: unsafe extern "C" fn(*mut c_void) -> c_int = unsafe { std::mem::transmute(sym(b"CGLSetCurrentContext\0").ok_or("no CGLSetCurrentContext")?) };
    let attrs: [c_int; 3] = [96, 8, 0];
    let mut pix = std::ptr::null_mut();
    let mut n = 0;
    if unsafe { choose(attrs.as_ptr(), &mut pix, &mut n) } != 0 || pix.is_null() {
        let plain: [c_int; 1] = [0];
        if unsafe { choose(plain.as_ptr(), &mut pix, &mut n) } != 0 || pix.is_null() {
            return Err("CGL found no pixel format".into());
        }
    }
    let mut ctx = std::ptr::null_mut();
    if unsafe { create(pix, std::ptr::null_mut(), &mut ctx) } != 0 || ctx.is_null() || unsafe { set_current(ctx) } != 0 {
        return Err("CGL could not make an OpenGL context".into());
    }
    let gl = Gl::load(&|n: &str| {
        let c = std::ffi::CString::new(n).ok()?;
        unsafe { lib.get::<Proc>(c.as_bytes_with_nul()) }.ok().map(|s| *s)
    })
    .ok_or("the OpenGL driver lacks framebuffer objects")?;
    Ok(Ctx { gl, id: next_id(), _keep: vec![lib] })
}

#[cfg(windows)]
unsafe fn make() -> Result<Ctx, String> {
    #[repr(C)]
    struct Pfd {
        size: u16,
        version: u16,
        flags: u32,
        pixel_type: u8,
        color_bits: u8,
        rest: [u8; 6],
        alpha_bits: u8,
        alpha_shift: u8,
        accum: [u8; 5],
        depth_bits: u8,
        stencil_bits: u8,
        aux: u8,
        layer_type: u8,
        reserved: u8,
        masks: [u32; 3],
    }
    let opengl = unsafe { libloading::Library::new("opengl32.dll") }.map_err(|e| format!("no opengl32.dll: {e}"))?;
    let user = unsafe { libloading::Library::new("user32.dll") }.map_err(|e| e.to_string())?;
    let gdi = unsafe { libloading::Library::new("gdi32.dll") }.map_err(|e| e.to_string())?;
    let s = |l: &libloading::Library, n: &[u8]| unsafe { l.get::<*const c_void>(n) }.ok().map(|s| *s).filter(|p| !p.is_null());
    let create_window: unsafe extern "system" fn(u32, *const u16, *const u16, u32, c_int, c_int, c_int, c_int, *mut c_void, *mut c_void, *mut c_void, *mut c_void) -> *mut c_void = unsafe { std::mem::transmute(s(&user, b"CreateWindowExW\0").ok_or("no CreateWindowExW")?) };
    let get_dc: unsafe extern "system" fn(*mut c_void) -> *mut c_void = unsafe { std::mem::transmute(s(&user, b"GetDC\0").ok_or("no GetDC")?) };
    let choose: unsafe extern "system" fn(*mut c_void, *const Pfd) -> c_int = unsafe { std::mem::transmute(s(&gdi, b"ChoosePixelFormat\0").ok_or("no ChoosePixelFormat")?) };
    let set_format: unsafe extern "system" fn(*mut c_void, c_int, *const Pfd) -> c_int = unsafe { std::mem::transmute(s(&gdi, b"SetPixelFormat\0").ok_or("no SetPixelFormat")?) };
    let create: unsafe extern "system" fn(*mut c_void) -> *mut c_void = unsafe { std::mem::transmute(s(&opengl, b"wglCreateContext\0").ok_or("no wglCreateContext")?) };
    let make_current: unsafe extern "system" fn(*mut c_void, *mut c_void) -> c_int = unsafe { std::mem::transmute(s(&opengl, b"wglMakeCurrent\0").ok_or("no wglMakeCurrent")?) };
    let wgl_get: unsafe extern "system" fn(*const c_char) -> Option<Proc> = unsafe { std::mem::transmute(s(&opengl, b"wglGetProcAddress\0").ok_or("no wglGetProcAddress")?) };
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "\0".encode_utf16().collect();
    let hwnd = unsafe { create_window(0, class.as_ptr(), title.as_ptr(), 0x8000_0000, 0, 0, 16, 16, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
    if hwnd.is_null() {
        return Err("could not make a hidden window for OpenGL".into());
    }
    let dc = unsafe { get_dc(hwnd) };
    let pfd = Pfd { size: std::mem::size_of::<Pfd>() as u16, version: 1, flags: 0x4 | 0x20 | 0x1, pixel_type: 0, color_bits: 32, rest: [0; 6], alpha_bits: 8, alpha_shift: 0, accum: [0; 5], depth_bits: 24, stencil_bits: 8, aux: 0, layer_type: 0, reserved: 0, masks: [0; 3] };
    let fmt = unsafe { choose(dc, &pfd) };
    if fmt == 0 || unsafe { set_format(dc, fmt, &pfd) } == 0 {
        return Err("no OpenGL pixel format for the hidden window".into());
    }
    let ctx = unsafe { create(dc) };
    if ctx.is_null() || unsafe { make_current(dc, ctx) } == 0 {
        return Err("WGL could not make an OpenGL context".into());
    }
    let gl = Gl::load(&|n: &str| {
        let c = std::ffi::CString::new(n).ok()?;
        unsafe { wgl_get(c.as_ptr()) }.filter(|p| (*p as usize) > 3 && (*p as usize) != usize::MAX).or_else(|| unsafe { opengl.get::<Proc>(c.as_bytes_with_nul()) }.ok().map(|s| *s))
    })
    .ok_or("the OpenGL driver lacks framebuffer objects")?;
    Ok(Ctx { gl, id: next_id(), _keep: vec![opengl, user, gdi] })
}
