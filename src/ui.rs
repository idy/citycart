//! Vibrant PopKart / Mario Kart arcade 640×480 logical 4:3 UI layer powered by
//! `rayui::paint::Painter`, featuring crisp outlined arcade lettering, checkered
//! racing ribbons, sunlit sky & drifting clouds, and anime boost speedlines.

use crate::m3::{rgb, rgba};
use raylib_sys::{self as ffi, Camera2D, Color, Rectangle, Vector2};
use rayui::paint::Painter;
use rayui::platform::fonts::{Fonts as UiFonts, Weight};
use rayui::theme::Theme;
use std::cell::RefCell;

pub const W: f32 = 640.0;
pub const H: f32 = 480.0;

pub mod pal {
    use crate::m3::rgb;
    use raylib_sys::Color;
    pub const INK: Color = rgb(0x131D36);
    pub const NAVY: Color = rgb(0x0F172A);
    pub const SLATE: Color = rgb(0x1E293B);
    pub const CARD: Color = rgb(0x172442);
    pub const ROYAL: Color = rgb(0x1D5CE5);
    pub const GOLD: Color = rgb(0xFFD228);
    pub const AMBER: Color = rgb(0xF59E0B);
    pub const CYAN: Color = rgb(0x1EE0FA);
    pub const SKY: Color = rgb(0x38BDF8);
    pub const CORAL: Color = rgb(0xF43F5E);
    pub const RED: Color = rgb(0xE8362D);
    pub const EMERALD: Color = rgb(0x22D68A);
    pub const CREAM: Color = rgb(0xFFFDF7);
    pub const MUTED: Color = rgb(0xCBD5E1);
    pub const WHITE: Color = rgb(0xFFFFFF);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f32,
    pub ox: f32,
    pub oy: f32,
    pub px: f32,
}

const SEED_GLYPHS: &[&str] = &[
    "城市卡丁车 极速开跑 赛事与赛道 车库与改装 驾照考场 漂移练习场 计时赛 幽灵车 卡点赛 末位淘汰赛 大奖赛 世界巡回杯",
    "新手执照 初级驾照 中级驾照 高级驾照 都市车神 上海外滩 黄浦江 街道赛 引擎 轮胎 氮气罐 漂移芯片 涂装 氮气焰",
    "巅峰 报废 换币 买车 升级 已满级 金币不足 不可报废最后一台车 换胎完成 进站换胎中 未进站罚时 排位赛 正赛",
    "小喷 双喷 断位漂移 拖漂 贴墙漂 尾流加速 起步超级喷 氮气推进 完赛 冠军 银牌 铜牌 金牌 新纪录 语言 暂停 继续 重开 返回",
    "小黄车押金 豆腐店 速度 漂移 集气 氮气 里程 剩余 确认 返回 切换 旋转 考核通过 水杯 辅助 开关 积分榜 下一轮",
    "反打方向回正 绿灯时按油门 松开再点油门 震动反馈",
    "左弯 右弯 发卡弯 米 ° 前车 后车 并排 秒",
    "背景音乐 标准 配乐 音量 镜头特效 油门小喷窗口 正在漂移 加速带 最后一圈",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,:/-+%!?()[]#·×✓⚠",
];

thread_local! {
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
}

fn surface_px() -> (f32, f32, f32) {
    unsafe {
        if cfg!(target_os = "macos") {
            (ffi::GetRenderWidth() as f32, ffi::GetRenderHeight() as f32, 1.0)
        } else {
            (
                ffi::GetScreenWidth() as f32,
                ffi::GetScreenHeight() as f32,
                ffi::GetWindowScaleDPI().x.max(1.0),
            )
        }
    }
}

pub fn begin_frame() -> View {
    let (sw, sh, dpi) = surface_px();
    let zoom = (sw / W).min(sh / H).max(0.05);
    let view = View {
        zoom,
        ox: ((sw - W * zoom) * 0.5).floor(),
        oy: ((sh - H * zoom) * 0.5).floor(),
        px: zoom * dpi,
    };
    PAINTER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let next = match guard.take() {
            Some(same) if (same.dpi - view.px).abs() <= 1e-3 => same,
            Some(old) => {
                let mut fonts = old.fonts;
                fonts.clear();
                let mut p = Painter::new(fonts, Theme::default());
                p.scale = 1.0;
                p.dpi = view.px;
                p
            }
            None => {
                let mut p = Painter::new(UiFonts::new(SEED_GLYPHS.iter().copied()), Theme::default());
                p.scale = 1.0;
                p.dpi = view.px;
                p
            }
        };
        guard.insert(next).begin_frame();
    });
    view
}

/// Exact OpenGL framebuffer canvas rect `(x, y_top, w, h, fb_w, fb_h)` matching `gizlet/overeaten`.
pub fn canvas_rect(view: View) -> (i32, i32, i32, i32, i32, i32) {
    let (fw, fh, k) = unsafe {
        let (rw, rh) = (ffi::GetRenderWidth(), ffi::GetRenderHeight());
        let k = if cfg!(target_os = "macos") {
            1.0
        } else {
            rw as f32 / ffi::GetScreenWidth().max(1) as f32
        };
        (rw, rh, k)
    };
    let x = (view.ox * k).round() as i32;
    let y = (view.oy * k).round() as i32;
    let w = (W * view.zoom * k).round() as i32;
    let h = (H * view.zoom * k).round() as i32;
    (x, y, w, h, fw, fh)
}

pub fn unload() {
    PAINTER.with(|slot| {
        slot.borrow_mut().take();
    });
}

pub fn camera2d(view: View) -> Camera2D {
    Camera2D {
        offset: Vector2 { x: view.ox, y: view.oy },
        target: Vector2 { x: 0.0, y: 0.0 },
        rotation: 0.0,
        zoom: view.zoom,
    }
}

fn with_painter<R>(f: impl FnOnce(&mut Painter) -> R) -> R {
    PAINTER.with(|slot| {
        let mut g = slot.borrow_mut();
        let p = g.get_or_insert_with(|| {
            let mut p = Painter::new(UiFonts::new(SEED_GLYPHS.iter().copied()), Theme::default());
            p.scale = 1.0;
            p.dpi = 1.0;
            p
        });
        f(p)
    })
}

pub fn grad_v(x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
    unsafe {
        ffi::DrawRectangleGradientEx(
            Rectangle {
                x,
                y,
                width: w,
                height: h,
            },
            top,
            bottom,
            bottom,
            top,
        );
    }
}

/// Draws a bright PopKart daylight sky gradient + soft stylized floating clouds in 640×480 canvas space!
pub fn draw_sky_backdrop(top: Color, horizon: Color, time_s: f32) {
    grad_v(0.0, 0.0, W, H * 0.56, top, horizon);
    grad_v(0.0, H * 0.56, W, H * 0.44, horizon, horizon);
    // Warm sun glow in upper-right sky
    unsafe {
        ffi::DrawCircleGradient(
            Vector2 { x: 520.0, y: 68.0 },
            95.0,
            rgba(0xFFFBEB, 0.42),
            rgba(0xFFFBEB, 0.0),
        );
        // Soft fluffy drifting arcade clouds (minimal vertex count!)
        for i in 0..4 {
            let base_x = ((i as f32 * 185.0 + time_s * (4.0 + i as f32 * 1.2)) % (W + 140.0)) - 70.0;
            let cy = 46.0 + (i % 3) as f32 * 28.0;
            let col = rgba(0xFFFFFF, 0.62);
            ffi::DrawCircle(base_x as i32, cy as i32, 22.0, col);
            ffi::DrawCircle((base_x + 22.0) as i32, (cy - 5.0) as i32, 26.0, col);
            ffi::DrawCircle((base_x + 46.0) as i32, (cy + 1.0) as i32, 20.0, col);
            ffi::DrawRectangle((base_x - 2.0) as i32, (cy + 4.0) as i32, 50, 16, col);
        }
    }
}

/// Directional speed streaks along the edge, leaving the road and target clear.
pub fn draw_speedlines(intensity: f32, time_s: f32, accent: Color) {
    if intensity <= 0.05 {
        return;
    }
    let cx = W * 0.5;
    let cy = H * 0.50;
    unsafe {
        for i in 0..26 {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let lane = ((i * 19) % 31) as f32 / 30.0;
            let phase = (time_s * (2.15 + lane * 2.1) + i as f32 * 0.37).fract();
            let y = (lane - 0.48) * 1.78;
            let r0 = 192.0 + 153.0 * phase;
            let r1 = r0 + 18.0 + (36.0 + intensity * 37.0) * phase;
            let alpha = intensity * (0.29 + 0.49 * lane) * (4.0 * phase * (1.0 - phase));
            ffi::DrawLineEx(
                Vector2 { x: cx + side * r0, y: cy + y * r0 },
                Vector2 { x: cx + side * r1, y: cy + y * r1 },
                1.1 + intensity * phase * 2.0,
                with_alpha(if i % 5 < 2 { pal::WHITE } else { accent }, alpha),
            );
        }
    }
}

pub fn draw_contact_edges(color: Color, intensity: f32, side: f32) {
    let width = (18.0 + intensity * 61.0) as i32;
    let alpha = intensity * 0.65;
    let left = with_alpha(color, alpha * (0.57 - 0.43 * side));
    let right = with_alpha(color, alpha * (0.57 + 0.43 * side));
    let clear = with_alpha(color, 0.0);
    unsafe {
        ffi::DrawRectangleGradientH(0, 46, width, H as i32 - 96, left, clear);
        ffi::DrawRectangleGradientH(W as i32 - width, 46, width, H as i32 - 96, clear, right);
    }
}

/// A short kick along the edges at the instant an actual boost fires.
pub fn draw_boost_rush(phase: f32, power: f32, tint: Color) {
    if !(0.0..1.0).contains(&phase) {
        return;
    }
    let spread = ease_out_cubic(phase);
    let opacity = (phase * 9.0).min(1.0) * (1.0 - phase).powf(1.55) * power;
    let cx = W * 0.5;
    let cy = H * 0.48;
    for side in [-1.0, 1.0] {
        for (i, lane) in [-0.83, -0.53, -0.29, 0.23, 0.53, 0.84].into_iter().enumerate() {
            let inner = 164.0 + spread * 136.0 + i as f32 * 7.3;
            let outer = inner + (37.0 + power * 54.0) * (0.55 + 0.45 * spread);
            let width = (4.0 + power * 7.5) * (1.0 - 0.63 * phase);
            let at = |radius: f32, offset: f32| v2(cx + side * radius, cy + lane * radius + offset);
            let core = with_alpha(pal::CREAM, opacity * 0.86);
            let rim = with_alpha(tint, opacity * 0.45);
            let end = with_alpha(tint, 0.0);
            let points = [
                at(inner, -width * 0.10),
                at(outer, -width),
                at(outer, width),
                at(inner, width * 0.10),
            ];
            // Widen toward the edge and taper down to a bright point at the road.
            let [a, b, c, d] = if side > 0.0 { points } else { [points[3], points[2], points[1], points[0]] };
            quad(a, b, c, d, rim, end);
            unsafe {
                ffi::DrawLineEx(at(inner, 0.0), at(inner + (outer - inner) * 0.58, 0.0), 1.4 + power, core);
            }
        }
    }
}

/// Quiet matte surround for data that must stay legible over a moving road.
pub fn race_card(x: f32, y: f32, w: f32, h: f32) {
    rrect(x + 1.0, y + 2.0, w, h, 6.0, rgba(0x071019, 0.54));
    rrect(x, y, w, h, 6.0, rgba(0x101923, 0.94));
    rrect(x + 6.0, y + 1.0, w - 12.0, 1.0, 0.0, rgba(0xCEEAFF, 0.29));
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, radius: f32, fill: Color) {
    with_painter(|p| p.rect(x, y, w, h, radius, fill));
}

/// Small HUD markers share rayui's anti-aliased shape atlas.
pub fn disc(center: Vector2, radius: f32, color: Color) {
    with_painter(|p| p.circle(center.x, center.y, radius, color));
}

pub fn panel(x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    rrect(x + 2.0, y + 4.0, w, h, 14.0, rgba(0x0B1328, 0.36 * alpha));
    rrect(
        x,
        y,
        w,
        h,
        14.0,
        Color {
            a: (alpha * 255.0) as u8,
            ..pal::CARD
        },
    );
    rrect(x + 4.0, y + 2.0, w - 8.0, 2.5, 2.0, rgba(0xFFFFFF, 0.22 * alpha));
}

pub fn panel_border(x: f32, y: f32, w: f32, h: f32, fill: Color, border: Color) {
    rrect(x + 1.5, y + 3.5, w, h, 12.0, rgba(0x0B1328, 0.38));
    rrect(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 13.0, border);
    rrect(x, y, w, h, 11.0, fill);
    rrect(x + 4.0, y + 2.0, w - 8.0, 3.0, 2.0, rgba(0xFFFFFF, 0.25));
}

/// Crisp checkered racing stripe ribbon!
pub fn checker_bar(x: f32, y: f32, w: f32, h: f32) {
    let sq = h.max(6.0);
    let cols = (w / sq).ceil() as usize;
    unsafe {
        for i in 0..cols {
            let cx = x + i as f32 * sq;
            let cw = (x + w - cx).min(sq);
            let c1 = if i % 2 == 0 { pal::WHITE } else { pal::INK };
            let c2 = if i % 2 == 1 { pal::WHITE } else { pal::INK };
            ffi::DrawRectangle(cx as i32, y as i32, cw as i32 + 1, (h * 0.5) as i32 + 1, c1);
            ffi::DrawRectangle(cx as i32, (y + h * 0.5) as i32, cw as i32 + 1, (h * 0.5) as i32 + 1, c2);
        }
    }
}

pub fn bar(x: f32, y: f32, w: f32, h: f32, frac: f32, fill: Color) {
    rrect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, h * 0.5 + 1.0, rgba(0xFFFFFF, 0.22));
    rrect(x, y, w, h, h * 0.5, rgba(0x091022, 0.78));
    let k = frac.clamp(0.0, 1.0);
    if k > 0.01 {
        let fw = (w * k).max(h);
        rrect(x, y, fw, h, h * 0.5, fill);
        rrect(
            x + 2.0,
            y + 1.5,
            (fw - 4.0).max(2.0),
            h * 0.32,
            h * 0.2,
            rgba(0xFFFFFF, 0.35),
        );
    }
}

pub fn measure(s: &str, size: f32, bold: bool) -> f32 {
    with_painter(|p| {
        p.fonts.ensure(s);
        p.measure(s, size, if bold { Weight::Bold } else { Weight::Regular })
    })
}

pub fn text(s: &str, x: f32, y: f32, size: f32, color: Color, bold: bool, align: Align) -> f32 {
    with_painter(|p| {
        p.fonts.ensure(s);
        let w = if bold { Weight::Bold } else { Weight::Regular };
        let tw = p.measure(s, size, w);
        let bx = match align {
            Align::Left => x,
            Align::Center => x - tw * 0.5,
            Align::Right => x - tw,
        };
        p.text(s, bx, y, size, w, color);
        tw
    })
}

/// Chunky PopKart outlined arcade lettering (crisp dark rim + bright fill, readable over bright daylight skies!).
pub fn text_outline(s: &str, x: f32, y: f32, size: f32, color: Color, align: Align) -> f32 {
    let d = (size * 0.075).clamp(1.2, 3.0);
    let rim = pal::INK;
    text(s, x, y + d * 1.4, size, rgba(0x060C1A, 0.55), true, align);
    for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
        text(s, x + dx, y + dy, size, rim, true, align);
    }
    text(s, x, y, size, color, true, align)
}

pub fn text_shadow(s: &str, x: f32, y: f32, size: f32, color: Color, bold: bool, align: Align) -> f32 {
    if bold && size >= 18.0 {
        return text_outline(s, x, y, size, color, align);
    }
    text(s, x + 1.2, y + 1.6, size, rgba(0x060C1A, 0.78), bold, align);
    text(s, x, y, size, color, bold, align)
}

pub fn pill_tag(label: &str, x: f32, y: f32, bg: Color, fg: Color) -> f32 {
    let tw = measure(label, 12.0, true);
    let pw = tw + 16.0;
    rrect(x, y + 1.5, pw, 20.0, 10.0, rgba(0x060C1A, 0.35));
    rrect(x, y, pw, 20.0, 10.0, bg);
    text(label, x + pw * 0.5, y + 3.0, 12.0, fg, true, Align::Center);
    pw
}

pub fn prompts(items: &[(&str, &str)]) {
    let mut widths = Vec::with_capacity(items.len());
    for &(k, desc) in items {
        let kw = measure(k, 11.5, true) + 14.0;
        let dw = measure(desc, 12.5, true);
        widths.push((kw, dw));
    }
    let total: f32 =
        widths.iter().map(|(kw, dw)| kw + dw + 5.0).sum::<f32>() + 12.0 * items.len().saturating_sub(1) as f32;
    let mut x = (W - 14.0 - total).max(14.0);
    rrect(
        x - 10.0,
        H - 34.0,
        (W - 14.0 - x + 18.0).min(W - 16.0),
        26.0,
        13.0,
        rgba(0x131D36, 0.86),
    );
    for ((k, desc), (kw, dw)) in items.iter().zip(widths) {
        rrect(x, H - 30.0, kw, 18.0, 6.0, pal::GOLD);
        text(k, x + kw * 0.5, H - 28.5, 11.5, pal::INK, true, Align::Center);
        text(desc, x + kw + 5.0, H - 29.0, 12.5, pal::WHITE, true, Align::Left);
        x += kw + dw + 17.0;
    }
}

pub fn letterbox(sw: f32, sh: f32, view: View) {
    let c = rgb(0x0B1020);
    unsafe {
        if view.ox > 0.5 {
            ffi::DrawRectangle(0, 0, view.ox as i32 + 1, sh as i32, c);
            ffi::DrawRectangle((view.ox + W * view.zoom) as i32, 0, sw as i32, sh as i32, c);
        }
        if view.oy > 0.5 {
            ffi::DrawRectangle(0, 0, sw as i32, view.oy as i32 + 1, c);
            ffi::DrawRectangle(0, (view.oy + H * view.zoom) as i32, sw as i32, sh as i32, c);
        }
    }
}

// ---------------------------------------------------------------------------
// Game-style shapes. Text above stays on rayui; everything here is geometry:
// slanted plates with an ink outline and a hard shadow, key caps, segmented
// bars, coins, bottles, the speed ring, signs and the screen wipe.
// ---------------------------------------------------------------------------

/// Horizontal lean of slanted plates: the top edge sits this many logical
/// pixels to the right of the bottom edge, per pixel of height.
pub const SLANT: f32 = 0.16;
pub const INK: Color = pal::INK;

pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    let c = 1.70158;
    1.0 + (c + 1.0) * t * t * t + c * t * t
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0..1 progress of an animation that starts `delay` s after `t0`, lasting `dur` s.
pub fn phase(t: f32, delay: f32, dur: f32) -> f32 {
    ((t - delay) / dur.max(1e-3)).clamp(0.0, 1.0)
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color {
        a: (c.a as f32 * a.clamp(0.0, 1.0)) as u8,
        ..c
    }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

pub fn lighten(c: Color, k: f32) -> Color {
    mix(c, Color { a: c.a, ..pal::WHITE }, k)
}

pub fn darken(c: Color, k: f32) -> Color {
    mix(
        c,
        Color {
            a: c.a,
            ..rgb(0x000000)
        },
        k,
    )
}

/// A filled quad `tl, tr, br, bl` (screen order) with top and bottom colours.
pub fn quad(tl: Vector2, tr: Vector2, br: Vector2, bl: Vector2, top: Color, bottom: Color) {
    unsafe {
        ffi::rlCheckRenderBatchLimit(6);
        ffi::rlSetTexture(ffi::rlGetTextureIdDefault());
        ffi::rlBegin(ffi::RL_TRIANGLES as i32);
        for (p, c) in [
            (tl, top),
            (bl, bottom),
            (br, bottom),
            (tl, top),
            (br, bottom),
            (tr, top),
        ] {
            ffi::rlColor4ub(c.r, c.g, c.b, c.a);
            ffi::rlTexCoord2f(0.5, 0.5);
            ffi::rlVertex2f(p.x, p.y);
        }
        ffi::rlEnd();
        ffi::rlSetTexture(0);
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

/// Parallelogram in the box (x, y, w, h), leaning right by `SLANT` × h.
pub fn slant(x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
    let k = h * SLANT * 0.5;
    quad(
        v2(x + k, y),
        v2(x + w + k, y),
        v2(x + w - k, y + h),
        v2(x - k, y + h),
        top,
        bottom,
    );
}

/// How a plate is drawn: `focus` 0..1 grows it and adds the white focus ring.
#[derive(Clone, Copy)]
pub struct Plate {
    pub top: Color,
    pub bottom: Color,
    pub focus: f32,
    pub dim: bool,
    pub border: f32,
    pub shadow: f32,
}

impl Plate {
    pub fn new(fill: Color) -> Plate {
        Plate {
            top: lighten(fill, 0.14),
            bottom: darken(fill, 0.06),
            focus: 0.0,
            dim: false,
            border: 2.5,
            shadow: 4.0,
        }
    }
    pub fn dark() -> Plate {
        Plate::new(rgba(0x16234A, 0.94))
    }
    pub fn focus(mut self, f: f32) -> Plate {
        self.focus = f;
        self
    }
    pub fn dim(mut self, d: bool) -> Plate {
        self.dim = d;
        self
    }
}

/// Draws a slanted plate and returns the (x, y, w, h) it occupies after the
/// focus scale, so callers can place text inside it.
pub fn plate(x: f32, y: f32, w: f32, h: f32, st: Plate, time_s: f32) -> (f32, f32, f32, f32) {
    let f = st.focus.clamp(0.0, 1.0);
    let s = 1.0 + 0.05 * ease_out_back(f);
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let (w, h) = (w * s, h * s);
    let (x, y) = (cx - w * 0.5, cy - h * 0.5);
    let b = st.border;
    let sh = st.shadow + 2.0 * f;
    slant(x + sh, y + sh, w, h, rgba(0x0B1328, 0.55), rgba(0x0B1328, 0.55));
    if f > 0.01 {
        let r = 3.0 * f;
        slant(
            x - b - r - 2.0,
            y - b - r - 2.0,
            w + 2.0 * (b + r + 2.0),
            h + 2.0 * (b + r + 2.0),
            INK,
            INK,
        );
        slant(
            x - b - r,
            y - b - r,
            w + 2.0 * (b + r),
            h + 2.0 * (b + r),
            pal::WHITE,
            pal::WHITE,
        );
    }
    slant(x - b, y - b, w + 2.0 * b, h + 2.0 * b, INK, INK);
    let (top, bottom) = if st.dim {
        (darken(st.top, 0.32), darken(st.bottom, 0.32))
    } else {
        (st.top, st.bottom)
    };
    slant(x, y, w, h, top, bottom);
    slant(
        x + 3.0,
        y + 2.0,
        w - 6.0,
        (h * 0.16).clamp(2.0, 6.0),
        rgba(0xFFFFFF, 0.24),
        rgba(0xFFFFFF, 0.06),
    );
    if f > 0.5 {
        // A light sweep across the focused plate every 1.9 s.
        let p = (time_s / 1.9).fract() / 0.55;
        if p < 1.0 {
            let bw = (w * 0.16).max(14.0);
            let bx = x + (w + bw) * p - bw;
            let a = (1.0 - (2.0 * p - 1.0).abs()) * 0.42;
            let l = bx.max(x + 4.0);
            let r = (bx + bw).min(x + w - 4.0);
            if r > l {
                slant(l, y + 2.0, r - l, h - 4.0, rgba(0xFFFFFF, a), rgba(0xFFFFFF, a * 0.4));
            }
        }
    }
    (x, y, w, h)
}

/// A yellow key cap with the button's name, centred on `cy`. Returns its width.
pub fn key_cap(label: &str, x: f32, cy: f32, alpha: f32) -> f32 {
    let size = 11.5;
    let tw = measure(label, size, true);
    let w = (tw + 12.0).max(20.0);
    let h = 19.0;
    let y = cy - h * 0.5;
    rrect(x, y + 2.0, w, h, h * 0.5, with_alpha(INK, alpha));
    rrect(
        x - 1.5,
        y - 1.5,
        w + 3.0,
        h + 3.0,
        h * 0.5 + 1.5,
        with_alpha(INK, alpha),
    );
    rrect(x, y, w, h, h * 0.5, with_alpha(pal::GOLD, alpha));
    text(
        label,
        x + w * 0.5,
        y + 3.0,
        size,
        with_alpha(INK, alpha),
        true,
        Align::Center,
    );
    w
}

/// Bottom-right button hints: key caps on a dark slanted bar.
pub fn hint_bar(items: &[(&str, &str)]) {
    let gap = 12.0;
    let mut widths = Vec::with_capacity(items.len());
    for &(k, d) in items {
        let kw = (measure(k, 11.5, true) + 12.0).max(20.0);
        widths.push((kw, measure(d, 12.0, true)));
    }
    let total: f32 = widths.iter().map(|(k, d)| k + 5.0 + d).sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let h = 26.0;
    let y = H - h - 8.0;
    let x0 = W - 16.0 - total;
    slant(x0 - 14.0, y, total + 26.0, h, rgba(0x131D36, 0.9), rgba(0x131D36, 0.9));
    let mut x = x0;
    for ((k, d), (kw, dw)) in items.iter().zip(widths) {
        key_cap(k, x, y + h * 0.5, 1.0);
        text(d, x + kw + 5.0, y + 6.0, 12.0, pal::WHITE, true, Align::Left);
        x += kw + 5.0 + dw + gap;
    }
}

/// Segmented slanted bar; `gain` (0..1 of the full width) blinks after `frac`.
pub fn seg_bar(x: f32, y: f32, w: f32, h: f32, frac: f32, col: Color, gain: f32, time_s: f32) {
    let seg = 11.0;
    let gap = 2.5;
    let n = ((w + gap) / (seg + gap)).floor().max(1.0) as usize;
    let sw = (w - gap * (n - 1) as f32) / n as f32;
    let blink = 0.35 + 0.65 * (0.5 + 0.5 * (time_s * 7.0).sin());
    for i in 0..n {
        let a = i as f32 / n as f32;
        let sx = x + i as f32 * (sw + gap);
        let c = if a < frac - 1e-4 {
            col
        } else if a < frac + gain - 1e-4 {
            with_alpha(pal::EMERALD, blink)
        } else {
            rgba(0xFFFFFF, 0.14)
        };
        slant(sx, y, sw, h, lighten(c, 0.2), c);
    }
}

/// A gold coin with an ink rim.
pub fn coin(cx: f32, cy: f32, r: f32) {
    disc(v2(cx, cy + 1.5), r + 1.5, INK);
    disc(v2(cx, cy), r + 1.5, INK);
    disc(v2(cx, cy), r, rgb(0xE5A400));
    disc(v2(cx - r * 0.12, cy - r * 0.12), r * 0.78, pal::GOLD);
    disc(v2(cx - r * 0.32, cy - r * 0.34), r * 0.24, rgba(0xFFF6C2, 0.9));
}

/// Coin chip: dark rounded pill with a coin and an amount.
pub fn coin_chip(right: f32, y: f32, amount: &str, size: f32) -> f32 {
    let tw = measure(amount, size, true);
    let h = size + 12.0;
    let w = tw + h + 16.0;
    let x = right - w;
    rrect(x - 2.0, y - 2.0, w + 4.0, h + 4.0, h * 0.5 + 2.0, INK);
    rrect(x, y, w, h, h * 0.5, rgba(0x16234A, 0.96));
    coin(x + h * 0.5 + 2.0, y + h * 0.5, h * 0.32);
    text(
        amount,
        x + h + 6.0,
        y + (h - size) * 0.5 - 1.0,
        size,
        pal::GOLD,
        true,
        Align::Left,
    );
    w
}

/// An N2O bottle; `full` lights it up.
pub fn bottle(x: f32, y: f32, w: f32, h: f32, full: bool, time_s: f32) {
    let r = w * 0.45;
    unsafe {
        ffi::DrawRectangleRec(
            Rectangle {
                x: x + w * 0.3,
                y: y - 7.0,
                width: w * 0.4,
                height: 8.0,
            },
            INK,
        );
        ffi::DrawRectangleRec(
            Rectangle {
                x: x + w * 0.36,
                y: y - 5.0,
                width: w * 0.28,
                height: 5.0,
            },
            pal::MUTED,
        );
    }
    rrect(x + 3.0, y + 3.0, w, h, r, rgba(0x0B1328, 0.55));
    rrect(x - 2.0, y - 2.0, w + 4.0, h + 4.0, r + 2.0, INK);
    if full {
        let glow = 0.5 + 0.5 * (time_s * 5.0).sin();
        unsafe {
            ffi::DrawCircleGradient(
                v2(x + w * 0.5, y + h * 0.5),
                h * 0.75,
                rgba(0x1EE0FA, 0.28 * glow),
                rgba(0x1EE0FA, 0.0),
            )
        };
        rrect(x, y, w, h, r, rgb(0x0891B2));
        rrect(x, y, w * 0.8, h, r, pal::CYAN);
        rrect(x + w * 0.22, y + 4.0, w * 0.18, h - 10.0, w * 0.1, rgba(0xFFFFFF, 0.6));
    } else {
        rrect(x, y, w, h, r, rgb(0x2A3555));
    }
}

/// Arc speedometer ring from 135° to 405° (clockwise), filled to `frac`.
pub fn speed_ring(cx: f32, cy: f32, r_in: f32, r_out: f32, frac: f32) {
    let start = 135.0;
    let span = 270.0;
    let c = v2(cx, cy);
    unsafe {
        ffi::DrawRing(c, r_in - 4.0, r_out + 4.0, start, start + span, 40, rgba(0x131D36, 0.9));
        let n = 30;
        let lit = (frac.clamp(0.0, 1.0) * n as f32).round() as i32;
        for i in 0..lit {
            let a0 = start + span * i as f32 / n as f32;
            let a1 = start + span * (i as f32 + 0.82) / n as f32;
            let t = i as f32 / n as f32;
            let col = if t < 0.6 {
                mix(pal::CYAN, pal::GOLD, t / 0.6)
            } else {
                mix(pal::GOLD, pal::RED, (t - 0.6) / 0.4)
            };
            ffi::DrawRing(c, r_in, r_out, a0, a1, 3, col);
        }
    }
}

/// Yellow diamond road sign with a turn arrow: `dir` -1 left, 1 right; a
/// hairpin draws a U-turn hook.
pub fn turn_sign(cx: f32, cy: f32, size: f32, dir: f32, hairpin: bool, pulse: f32) {
    let s = size * (1.0 + 0.06 * pulse);
    let d = |dx: f32, dy: f32| v2(cx + dx, cy + dy);
    let diamond = |r: f32, col: Color| quad(d(0.0, -r), d(r, 0.0), d(0.0, r), d(-r, 0.0), col, col);
    // shadow, ink rim, face
    let sh = |r: f32| {
        quad(
            d(4.0, -r + 4.0),
            d(r + 4.0, 4.0),
            d(4.0, r + 4.0),
            d(-r + 4.0, 4.0),
            rgba(0x0B1328, 0.5),
            rgba(0x0B1328, 0.5),
        )
    };
    sh(s + 3.0);
    diamond(s + 3.0, INK);
    diamond(s, pal::GOLD);
    let t = s * 0.11;
    unsafe {
        if hairpin {
            ffi::DrawRing(
                d(0.0, -s * 0.05),
                s * 0.22 - t * 0.5,
                s * 0.22 + t * 0.5,
                if dir < 0.0 { 0.0 } else { 180.0 },
                if dir < 0.0 { 180.0 } else { 360.0 },
                12,
                INK,
            );
            let ex = s * 0.22 * -dir;
            ffi::DrawLineEx(d(-ex, -s * 0.05), d(-ex, s * 0.45), t, INK);
            let hx = ex;
            ffi::DrawLineEx(d(hx, -s * 0.05), d(hx, s * 0.2), t, INK);
            ffi::DrawTriangle(
                d(hx - s * 0.18, s * 0.14),
                d(hx, s * 0.42),
                d(hx + s * 0.18, s * 0.14),
                INK,
            );
        } else {
            ffi::DrawLineEx(d(-dir * s * 0.2, s * 0.45), d(-dir * s * 0.2, -s * 0.02), t, INK);
            ffi::DrawLineEx(
                d(-dir * s * 0.2 - dir * t * 0.4, -s * 0.02),
                d(dir * s * 0.12, -s * 0.02),
                t,
                INK,
            );
            let tip = d(dir * s * 0.42, -s * 0.02);
            let a = d(dir * s * 0.1, -s * 0.26);
            let b = d(dir * s * 0.1, s * 0.22);
            if dir > 0.0 {
                ffi::DrawTriangle(a, b, tip, INK);
            } else {
                ffi::DrawTriangle(a, tip, b, INK);
            }
        }
    }
}

/// Sun rays turning around (cx, cy), fading out by `radius`.
pub fn rays(cx: f32, cy: f32, radius: f32, count: usize, rot: f32, col: Color) {
    let c = v2(cx, cy);
    let step = std::f32::consts::TAU / count as f32;
    for i in 0..count {
        let a0 = rot + i as f32 * step;
        let a1 = a0 + step * 0.5;
        let p0 = v2(cx + a0.cos() * radius, cy + a0.sin() * radius);
        let p1 = v2(cx + a1.cos() * radius, cy + a1.sin() * radius);
        unsafe {
            ffi::rlCheckRenderBatchLimit(3);
            ffi::rlSetTexture(ffi::rlGetTextureIdDefault());
            ffi::rlBegin(ffi::RL_TRIANGLES as i32);
            for (p, a) in [(c, col.a), (p1, 0), (p0, 0)] {
                ffi::rlColor4ub(col.r, col.g, col.b, a);
                ffi::rlTexCoord2f(0.5, 0.5);
                ffi::rlVertex2f(p.x, p.y);
            }
            ffi::rlEnd();
            ffi::rlSetTexture(0);
        }
    }
}

/// A track-stripe wipe covers the screen at the scene cut.
pub fn wipe(t: f32) {
    if t <= 0.0 || t >= 1.0 {
        return;
    }
    let e = ease_in_out(t);
    let bw = W * 1.5;
    let lean = H * 0.22;
    let x = -bw - lean + (W + bw + 2.0 * lean) * e;
    let band = |l: f32, r: f32, col: Color| {
        quad(
            v2(l + lean, -4.0),
            v2(r + lean, -4.0),
            v2(r, H + 4.0),
            v2(l, H + 4.0),
            col,
            col,
        );
    };
    band(x - 12.0, x - 4.0, rgb(0x294656));
    band(x - 4.0, x, rgb(0x80DFEA));
    band(x + bw, x + bw + 4.0, rgb(0xFFCE79));
    band(x + bw + 4.0, x + bw + 12.0, rgb(0x34495B));
    band(x, x + bw, rgb(0x141D27));
    band(x + 35.0, x + 36.0, rgb(0x445765));
    band(x + bw - 36.0, x + bw - 35.0, rgb(0x445765));
    let cell = 12.0;
    let rows = (H / cell).ceil() as i32 + 1;
    for (edge, flip) in [(x + 7.0, 0), (x + bw - 2.0 * cell - 7.0, 1)] {
        for j in 0..rows {
            for k in 0..2 {
                if (j + k + flip) % 2 == 0 {
                    continue;
                }
                let y0 = j as f32 * cell;
                let sh0 = lean * (1.0 - y0 / H);
                let sh1 = lean * (1.0 - (y0 + cell) / H);
                let l = edge + k as f32 * cell;
                quad(
                    v2(l + sh0, y0),
                    v2(l + cell + sh0, y0),
                    v2(l + cell + sh1, y0 + cell),
                    v2(l + sh1, y0 + cell),
                    rgb(0xB7C9D5),
                    rgb(0x728998),
                );
            }
        }
    }
}

/// Dark slanted ribbon with a coloured label plate, e.g. screen titles.
pub fn ribbon(label: &str, x: f32, y: f32, fill: Color, size: f32, time_s: f32) -> f32 {
    let tw = measure(label, size, true);
    let h = size + 14.0;
    let w = tw + 30.0;
    plate(x, y, w, h, Plate::new(fill), time_s);
    text_shadow(label, x + 15.0, y + 6.0, size, pal::WHITE, true, Align::Left);
    w
}

/// Simple stroke icons for menu tiles, drawn in a `size` box centred on (cx, cy).
#[derive(Clone, Copy)]
pub enum Icon {
    Flag,
    Trophy,
    Wrench,
    Card,
    Cone,
    Engine,
    Wheel,
    Bottle,
    Chip,
    Paint,
    Car,
    Scrap,
    Timer,
    Gate,
    Knockout,
    F1,
    Globe,
}

pub fn icon(kind: Icon, cx: f32, cy: f32, size: f32, col: Color) {
    let s = size * 0.5;
    let t = (size * 0.09).max(2.0);
    let p = |x: f32, y: f32| v2(cx + x * s, cy + y * s);
    unsafe {
        let line = |a: Vector2, b: Vector2| ffi::DrawLineEx(a, b, t, col);
        let ring = |c: Vector2, r: f32| ffi::DrawRing(c, r * s - t * 0.5, r * s + t * 0.5, 0.0, 360.0, 24, col);
        match kind {
            Icon::Flag => {
                line(p(-0.6, 0.9), p(-0.6, -0.9));
                quad(p(-0.6, -0.9), p(0.7, -0.9), p(0.35, -0.3), p(-0.6, -0.3), col, col);
                quad(
                    p(-0.6, -0.3),
                    p(0.35, -0.3),
                    p(0.7, 0.25),
                    p(-0.6, 0.25),
                    with_alpha(col, 0.55),
                    with_alpha(col, 0.55),
                );
            }
            Icon::Trophy => {
                quad(p(-0.55, -0.85), p(0.55, -0.85), p(0.3, 0.15), p(-0.3, 0.15), col, col);
                ring(p(-0.62, -0.45), 0.28);
                ring(p(0.62, -0.45), 0.28);
                line(p(0.0, 0.15), p(0.0, 0.6));
                quad(p(-0.45, 0.6), p(0.45, 0.6), p(0.45, 0.85), p(-0.45, 0.85), col, col);
            }
            Icon::Wrench => {
                line(p(-0.7, 0.7), p(0.25, -0.25));
                ring(p(0.42, -0.42), 0.34);
                line(p(-0.62, 0.55), p(-0.48, 0.7));
            }
            Icon::Card => {
                ffi::DrawRectangleLinesEx(
                    Rectangle {
                        x: cx - s * 0.9,
                        y: cy - s * 0.65,
                        width: s * 1.8,
                        height: s * 1.3,
                    },
                    t,
                    col,
                );
                ring(p(-0.38, -0.12), 0.22);
                line(p(-0.65, 0.38), p(-0.1, 0.38));
                line(p(0.15, -0.2), p(0.65, -0.2));
                line(p(0.15, 0.2), p(0.65, 0.2));
            }
            Icon::Cone => {
                quad(p(-0.15, -0.85), p(0.15, -0.85), p(0.55, 0.65), p(-0.55, 0.65), col, col);
                quad(p(-0.8, 0.65), p(0.8, 0.65), p(0.8, 0.85), p(-0.8, 0.85), col, col);
            }
            Icon::Engine => {
                ffi::DrawRectangleLinesEx(
                    Rectangle {
                        x: cx - s * 0.65,
                        y: cy - s * 0.35,
                        width: s * 1.1,
                        height: s * 0.9,
                    },
                    t,
                    col,
                );
                line(p(-0.35, -0.35), p(-0.35, -0.7));
                line(p(-0.6, -0.7), p(0.15, -0.7));
                line(p(0.45, -0.05), p(0.85, -0.05));
                line(p(0.85, -0.3), p(0.85, 0.25));
                line(p(-0.65, 0.1), p(-0.9, 0.1));
            }
            Icon::Wheel => {
                ring(p(0.0, 0.0), 0.8);
                ring(p(0.0, 0.0), 0.28);
                line(p(0.0, -0.8), p(0.0, -0.28));
                line(p(0.0, 0.8), p(0.0, 0.28));
                line(p(-0.8, 0.0), p(-0.28, 0.0));
                line(p(0.8, 0.0), p(0.28, 0.0));
            }
            Icon::Bottle => {
                ffi::DrawRectangleRoundedLinesEx(
                    Rectangle {
                        x: cx - s * 0.35,
                        y: cy - s * 0.55,
                        width: s * 0.7,
                        height: s * 1.4,
                    },
                    0.6,
                    8,
                    t,
                    col,
                );
                line(p(0.0, -0.55), p(0.0, -0.9));
                line(p(-0.25, -0.9), p(0.25, -0.9));
            }
            Icon::Chip => {
                ffi::DrawRectangleLinesEx(
                    Rectangle {
                        x: cx - s * 0.5,
                        y: cy - s * 0.5,
                        width: s,
                        height: s,
                    },
                    t,
                    col,
                );
                for k in [-0.25f32, 0.25] {
                    line(p(k, -0.5), p(k, -0.85));
                    line(p(k, 0.5), p(k, 0.85));
                    line(p(-0.5, k), p(-0.85, k));
                    line(p(0.5, k), p(0.85, k));
                }
            }
            Icon::Paint => {
                ffi::DrawCircleV(p(-0.3, 0.2), s * 0.45, col);
                ffi::DrawCircleV(p(0.35, -0.15), s * 0.35, with_alpha(col, 0.6));
                line(p(0.2, 0.75), p(0.8, -0.8));
            }
            Icon::Car => {
                quad(p(-0.85, -0.05), p(0.85, -0.05), p(0.85, 0.4), p(-0.85, 0.4), col, col);
                quad(
                    p(-0.4, -0.55),
                    p(0.35, -0.55),
                    p(0.6, -0.05),
                    p(-0.6, -0.05),
                    with_alpha(col, 0.7),
                    with_alpha(col, 0.7),
                );
                ffi::DrawCircleV(p(-0.5, 0.45), s * 0.24, col);
                ffi::DrawCircleV(p(0.5, 0.45), s * 0.24, col);
            }
            Icon::Scrap => {
                line(p(-0.7, -0.7), p(0.7, 0.7));
                line(p(0.7, -0.7), p(-0.7, 0.7));
                ring(p(0.0, 0.0), 0.85);
            }
            Icon::Timer => {
                ring(p(0.0, 0.1), 0.72);
                line(p(0.0, 0.1), p(0.0, -0.35));
                line(p(0.0, 0.1), p(0.3, 0.3));
                line(p(-0.25, -0.85), p(0.25, -0.85));
            }
            Icon::Gate => {
                line(p(-0.7, 0.85), p(-0.7, -0.6));
                line(p(0.7, 0.85), p(0.7, -0.6));
                quad(p(-0.9, -0.85), p(0.9, -0.85), p(0.9, -0.45), p(-0.9, -0.45), col, col);
            }
            Icon::Knockout => {
                for (k, x) in [-0.55f32, 0.0, 0.55].iter().enumerate() {
                    let c = if k == 2 { with_alpha(col, 0.35) } else { col };
                    ffi::DrawCircleV(p(*x, 0.0), s * 0.22, c);
                }
                line(p(0.3, -0.35), p(0.8, 0.35));
            }
            Icon::F1 => {
                quad(p(-0.9, -0.1), p(0.9, -0.1), p(0.9, 0.2), p(-0.9, 0.2), col, col);
                quad(p(0.55, -0.55), p(0.95, -0.55), p(0.95, -0.1), p(0.55, -0.1), col, col);
                ffi::DrawCircleV(p(-0.55, 0.35), s * 0.28, col);
                ffi::DrawCircleV(p(0.55, 0.35), s * 0.28, col);
            }
            Icon::Globe => {
                ring(p(0.0, 0.0), 0.8);
                line(p(-0.8, 0.0), p(0.8, 0.0));
                ffi::DrawRing(p(0.0, 0.0), s * 0.38 - t * 0.5, s * 0.38 + t * 0.5, 0.0, 360.0, 24, col);
                line(p(0.0, -0.8), p(0.0, 0.8));
            }
        }
    }
}
