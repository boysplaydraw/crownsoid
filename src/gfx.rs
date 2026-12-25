use std::ffi::{c_char, c_void, CString};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct V(pub f32, pub f32);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect(pub f32, pub f32, pub f32, pub f32);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Camera(pub V, pub V, pub f32, pub f32);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Texture([u32; 5]);
#[cfg(any(windows, target_os = "macos"))]
impl Texture {
    pub fn valid(self)->bool { self.0[0]!=0 }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Font(i32, i32, i32, pub Texture, *mut c_void, *mut c_void);
pub type Color = u32;
pub const fn rgb(v: u32) -> Color {
    (v << 8 | 255).to_be()
}
extern "C" {
    pub fn InitWindow(w: i32, h: i32, t: *const c_char);
    pub fn SetConfigFlags(f: u32);
    pub fn SetWindowMinSize(x: i32, y: i32);
    pub fn SetTargetFPS(f: i32);
    pub fn SetExitKey(k: i32);
    pub fn SetTraceLogLevel(l: i32);
    pub fn WindowShouldClose() -> bool;
    pub fn CloseWindow();
    pub fn BeginDrawing();
    pub fn EndDrawing();
    pub fn BeginMode2D(c: Camera);
    pub fn EndMode2D();
    pub fn ClearBackground(c: Color);
    pub fn GetScreenWidth() -> i32;
    pub fn GetScreenHeight() -> i32;
    pub fn GetMousePosition() -> V;
    pub fn GetMouseWheelMove() -> f32;
    pub fn IsMouseButtonDown(b: i32) -> bool;
    pub fn IsKeyPressedRepeat(k: i32) -> bool;
    pub fn IsMouseButtonPressed(b: i32) -> bool;
    pub fn IsKeyPressed(k: i32) -> bool;
    pub fn IsGamepadAvailable(g: i32) -> bool;
    pub fn IsGamepadButtonDown(g: i32, b: i32) -> bool;
    pub fn IsGamepadButtonPressed(g: i32, b: i32) -> bool;
    pub fn GetGamepadAxisMovement(g: i32, a: i32) -> f32;
    pub fn GetTime() -> f64;
    pub fn ToggleBorderlessWindowed();
    pub fn LoadFontFromMemory(
        ext: *const c_char,
        b: *const u8,
        len: i32,
        size: i32,
        points: *mut i32,
        n: i32,
    ) -> Font;
    pub fn SetTextureFilter(t: Texture, filter: i32);
    pub fn UnloadFont(f: Font);
    pub fn DrawTextEx(f: Font, t: *const c_char, v: V, size: f32, spacing: f32, c: Color);
    pub fn MeasureTextEx(f: Font, t: *const c_char, size: f32, spacing: f32) -> V;
    pub fn DrawRectangleRounded(r: Rect, radius: f32, segs: i32, c: Color);
    pub fn DrawLineEx(a: V, b: V, w: f32, c: Color);
    pub fn DrawRectangle(x: i32, y: i32, w: i32, h: i32, c: Color);
    pub fn DrawCircle(x: i32, y: i32, r: f32, c: Color);
    pub fn TakeScreenshot(name: *const c_char);
    pub fn SetClipboardText(text: *const c_char);
}
pub fn copy_clipboard(s: &str) {
    if let Ok(text) = CString::new(s) {
        unsafe { SetClipboardText(text.as_ptr()) }
    }
}
pub fn panel(r: Rect, c: u32) {
    unsafe { DrawRectangleRounded(r, 0.19, 12, rgb(c)) }
}
pub fn label(f: Font, s: &str, x: f32, y: f32, size: f32, c: u32) {
    let text = CString::new(s).unwrap_or_default();
    unsafe { DrawTextEx(f, text.as_ptr(), V(x, y), size, 0.6, rgb(c)) }
}
pub fn width(f: Font, s: &str, size: f32) -> f32 {
    unsafe { MeasureTextEx(f, CString::new(s).unwrap_or_default().as_ptr(), size, 0.6).0 }
}

#[repr(C)]
pub struct Image(pub *mut c_void, pub i32, pub i32, pub i32, pub i32);
extern "C" {
    pub fn LoadTextureFromImage(image: Image) -> Texture;
    pub fn UnloadTexture(texture: Texture);
    pub fn DrawTexturePro(
        texture: Texture,
        src: Rect,
        dst: Rect,
        origin: V,
        angle: f32,
        tint: Color,
    );
    pub fn DrawRing(
        center: V,
        inner: f32,
        outer: f32,
        start: f32,
        end: f32,
        segments: i32,
        color: Color,
    );
    pub fn DrawTriangle(a: V, b: V, c: V, color: Color);
}
