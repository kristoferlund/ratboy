//! Same frame, same cell box: half-blocks left, octants right, as HTML.
use ratatui::{
    buffer::Buffer, layout::Rect, style::Color, symbols::pixel::OCTANTS, widgets::Widget,
};
use ratboy::{
    emu::Emulator,
    widgets::{blit, game_size, paint_octants},
};
use ratcn::{CanvasWidget, Pixels};
use std::{collections::HashMap, fmt::Write as _};

fn hex(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => "#111".into(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (out, cols) = (&args[1], args[2].parse::<u16>().unwrap());
    let octants: HashMap<char, usize> = OCTANTS.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let mut html = String::from(
        "<html><body style='margin:0;background:#0a0a0a;color:#ddd;font:14px sans-serif'>",
    );
    for path in &args[3..] {
        let rom = std::fs::read(path).unwrap();
        let mut emu = Emulator::new(&rom, None).unwrap();
        emu.set_palette([
            [0x9b, 0xbc, 0x0f],
            [0x8b, 0xac, 0x0f],
            [0x30, 0x62, 0x30],
            [0x0f, 0x38, 0x0f],
        ]);
        for _ in 0..600 {
            emu.run_frame();
        }
        let frame = emu.frame().to_vec();
        let rows = 80;
        // Half blocks: 1 x 2 per cell.
        let (hw, hh) = game_size(Rect::new(0, 0, cols, rows), false);
        let area = Rect::new(0, 0, hw, hh / 2);
        let mut a = Buffer::empty(area);
        let mut px = Pixels::for_area(area);
        blit(&mut px, &frame, 0, 0, hw, hh);
        CanvasWidget::new(&px).render(area, &mut a);
        // Octants: 2 x 4 per cell, same number of columns.
        let (ow, oh) = game_size(Rect::new(0, 0, cols * 2, rows * 2), false);
        let oarea = Rect::new(0, 0, ow.div_ceil(2), oh.div_ceil(4));
        let mut b = Buffer::empty(oarea);
        paint_octants(&mut b, oarea, &frame, ow, oh);
        let _ = write!(
            html,
            "<p>{path} — {cols} cells wide: half-blocks {hw}×{hh}px ({}×{} cells) vs octants {ow}×{oh}px ({}×{} cells)</p><div style='display:flex;gap:40px;align-items:flex-start'>",
            area.width, area.height, oarea.width, oarea.height
        );
        for buf in [&a, &b] {
            html.push_str("<div>");
            for y in 0..buf.area.height {
                html.push_str("<div style='display:flex;height:20px'>");
                for x in 0..buf.area.width {
                    let c = buf.cell((x, y)).unwrap();
                    let (fg, bg) = (hex(c.fg), hex(c.bg));
                    let ch = c.symbol().chars().next().unwrap_or(' ');
                    let pattern = match ch {
                        '▀' => Some(0b0000_1111usize),
                        '▄' => Some(0b1111_0000),
                        _ => octants.get(&ch).copied(),
                    };
                    html.push_str("<div style='display:grid;grid-template-columns:5px 5px;grid-template-rows:5px 5px 5px 5px;width:10px;height:20px'>");
                    for k in 0..8 {
                        let on = pattern.is_some_and(|p| p >> k & 1 == 1);
                        let _ = write!(
                            html,
                            "<div style='background:{}'></div>",
                            if on { &fg } else { &bg }
                        );
                    }
                    html.push_str("</div>");
                }
                html.push_str("</div>");
            }
            html.push_str("</div>");
        }
        html.push_str("</div>");
    }
    html.push_str("</body></html>");
    std::fs::write(out, html).unwrap();
}
