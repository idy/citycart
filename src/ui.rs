//! Crisp 640×480 logical 4:3 UI drawing layer powered by `rayui::paint::Painter`
//! (Inter + SpaceGrotesk + bundled CJK fallback on desktop/web and GizletSans on Gizlet OS).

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
    pub const NAVY: Color = rgb(0x0F172A);
    pub const SLATE: Color = rgb(0x1E293B);
    pub const CARD: Color = rgb(0x141E33);
    pub const GOLD: Color = rgb(0xFACC15);
    pub const AMBER: Color = rgb(0xF59E0B);
    pub const CYAN: Color = rgb(0x22D3EE);
    pub const SKY: Color = rgb(0x38BDF8);
    pub const CORAL: Color = rgb(0xF43F5E);
    pub const EMERALD: Color = rgb(0x34D399);
    pub const CREAM: Color = rgb(0xF8FAFC);
    pub const MUTED: Color = rgb(0x94A3B8);
    pub const LINE: Color = rgb(0x334155);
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

/// Seed frequent CJK/Latin UI strings at startup so Frame 1 renders with zero atlas stalls.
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

pub fn rrect(x: f32, y: f32, w: f32, h: f32, radius: f32, fill: Color) {
    with_painter(|p| p.rect(x, y, w, h, radius, fill));
}

pub fn panel(x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    rrect(x + 2.0, y + 3.0, w, h, 12.0, rgba(0x020617, 0.45 * alpha));
    rrect(x, y, w, h, 12.0, Color { a: (alpha * 255.0) as u8, ..pal::CARD });
    rrect(x, y, w, 2.0, 2.0, rgba(0x38BDF8, 0.35 * alpha));
}

pub fn panel_border(x: f32, y: f32, w: f32, h: f32, fill: Color, border: Color) {
    rrect(x - 1.5, y - 1.5, w + 3.0, h + 3.0, 12.0, border);
    rrect(x, y, w, h, 10.5, fill);
}

pub fn bar(x: f32, y: f32, w: f32, h: f32, frac: f32, fill: Color) {
    rrect(x, y, w, h, h * 0.5, rgba(0x020617, 0.65));
    let k = frac.clamp(0.0, 1.0);
    if k > 0.01 {
        let fw = (w * k).max(h);
        rrect(x, y, fw, h, h * 0.5, fill);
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

pub fn text_shadow(s: &str, x: f32, y: f32, size: f32, color: Color, bold: bool, align: Align) -> f32 {
    text(s, x + 1.0, y + 1.5, size, rgba(0x020617, 0.78), bold, align);
    text(s, x, y, size, color, bold, align)
}

pub fn pill_tag(label: &str, x: f32, y: f32, bg: Color, fg: Color) -> f32 {
    let tw = measure(label, 12.0, true);
    let pw = tw + 16.0;
    rrect(x, y, pw, 20.0, 10.0, bg);
    text(label, x + pw * 0.5, y + 3.0, 12.0, fg, true, Align::Center);
    pw
}

pub fn prompts(items: &[(&str, &str)]) {
    let mut widths = Vec::with_capacity(items.len());
    for &(k, desc) in items {
        let kw = measure(k, 11.5, true) + 14.0;
        let dw = measure(desc, 12.5, false);
        widths.push((kw, dw));
    }
    let total: f32 = widths.iter().map(|(kw, dw)| kw + dw + 5.0).sum::<f32>()
        + 12.0 * items.len().saturating_sub(1) as f32;
    let mut x = (W - 14.0 - total).max(14.0);
    rrect(x - 10.0, H - 34.0, (W - 14.0 - x + 18.0).min(W - 16.0), 26.0, 13.0, rgba(0x0F172A, 0.84));
    for ((k, desc), (kw, dw)) in items.iter().zip(widths) {
        rrect(x, H - 30.0, kw, 18.0, 6.0, pal::GOLD);
        text(k, x + kw * 0.5, H - 28.5, 11.5, pal::NAVY, true, Align::Center);
        text(desc, x + kw + 5.0, H - 29.0, 12.5, pal::CREAM, false, Align::Left);
        x += kw + dw + 17.0;
    }
}

pub fn letterbox(sw: f32, sh: f32, view: View) {
    let c = rgb(0x090D16);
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
