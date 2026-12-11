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
        ffi::DrawRectangleGradientEx(Rectangle { x, y, width: w, height: h }, top, bottom, bottom, top);
    }
}

/// Draws a bright PopKart daylight sky gradient + soft stylized floating clouds in 640×480 canvas space!
pub fn draw_sky_backdrop(top: Color, horizon: Color, time_s: f32) {
    grad_v(0.0, 0.0, W, H * 0.56, top, horizon);
    grad_v(0.0, H * 0.56, W, H * 0.44, horizon, horizon);
    // Warm sun glow in upper-right sky
    unsafe {
        ffi::DrawCircleGradient(Vector2 { x: 520.0, y: 68.0 }, 95.0, rgba(0xFFFBEB, 0.42), rgba(0xFFFBEB, 0.0));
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

/// Anime radial boost speedlines around screen edges when Nitro / Double-Boost / DRS is firing!
pub fn draw_speedlines(intensity: f32, time_s: f32, accent: Color) {
    if intensity <= 0.05 {
        return;
    }
    let a = (intensity.clamp(0.0, 1.0) * 0.65 * 255.0) as u8;
    let col = Color { a, ..accent };
    let cx = W * 0.5;
    let cy = H * 0.48;
    let rays = 18usize;
    unsafe {
        for i in 0..rays {
            let ang = (i as f32 / rays as f32) * std::f32::consts::TAU + (time_s * 12.0).floor() * 0.17;
            let r0 = 205.0 + ((i * 37) % 55) as f32;
            let r1 = 420.0;
            let p0 = Vector2 { x: cx + ang.cos() * r0, y: cy + ang.sin() * r0 };
            let p1 = Vector2 { x: cx + ang.cos() * r1, y: cy + ang.sin() * r1 };
            ffi::DrawLineEx(p0, p1, 2.2, col);
        }
    }
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, radius: f32, fill: Color) {
    with_painter(|p| p.rect(x, y, w, h, radius, fill));
}

pub fn panel(x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    rrect(x + 2.0, y + 4.0, w, h, 14.0, rgba(0x0B1328, 0.36 * alpha));
    rrect(x, y, w, h, 14.0, Color { a: (alpha * 255.0) as u8, ..pal::CARD });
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
        rrect(x + 2.0, y + 1.5, (fw - 4.0).max(2.0), h * 0.32, h * 0.2, rgba(0xFFFFFF, 0.35));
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
    let total: f32 = widths.iter().map(|(kw, dw)| kw + dw + 5.0).sum::<f32>()
        + 12.0 * items.len().saturating_sub(1) as f32;
    let mut x = (W - 14.0 - total).max(14.0);
    rrect(x - 10.0, H - 34.0, (W - 14.0 - x + 18.0).min(W - 16.0), 26.0, 13.0, rgba(0x131D36, 0.86));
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
