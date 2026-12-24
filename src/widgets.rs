//! The parts the main window is made of, drawn by hand: keys, and printing on the case around them.

use eframe::egui::{self, Align2, Color32, CursorIcon, FontFamily, FontId, Id, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::theme::{CASE, DIGITS_FONT, INK, Rgb, SOFT, TEXT_FONT, mix};

pub const WIDTH: f32 = 390.0;
pub const HEIGHT: f32 = 384.0;
pub const MARGIN: f32 = 28.0;

/// The sizes that make a key look like one, for a key of a given height.
struct KeyShape {
    side: f32,
    rim: f32,
    /// The front of the key below its top, which is what disappears when it goes down.
    front: f32,
    radius: f32,
    travel: f32,
    shadow: u8,
}

const BIG: KeyShape = KeyShape { side: 15.0, rim: 6.0, front: 30.0, radius: 30.0, travel: 16.0, shadow: 30 };
const SMALL: KeyShape = KeyShape { side: 4.0, rim: 2.0, front: 9.0, radius: 11.0, travel: 6.0, shadow: 8 };

/// Draws a key that goes down while it is pressed or `held_down`. Returns its top, for the printing.
fn key(ui: &mut Ui, id: Id, area: Rect, shape: &KeyShape, held_down: bool) -> (Response, Rect) {
    // A fixed id: egui's automatic ones depend on what else is on the screen, and the movement would jump whenever that changes.
    let response = ui.interact(area, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let down = held_down || response.is_pointer_button_down_on() || response.clicked();
    let travel = shape.travel * ui.ctx().animate_bool_with_time(id.with("down"), down, 0.07);
    let painter = ui.painter();
    let body = area.with_min_y(area.top() + travel);
    let shadow = egui::Shadow { offset: [0, (shape.front * 0.6 - travel) as i8], blur: shape.shadow, spread: 0, color: color(INK).gamma_multiply(0.7) };
    painter.add(shadow.as_shape(body, shape.radius as u8));
    shaded_rect(painter, body, shape.radius, [0xD6, 0xD9, 0xDF], [0xA9, 0xAF, 0xBA]);
    let size = vec2(area.width() - 2.0 * shape.side, area.height() - shape.rim - shape.front);
    let top = Rect::from_min_size(body.min + vec2(shape.side, shape.rim), size);
    shaded_rect(painter, top, shape.radius * 0.8, [0xFF, 0xFF, 0xFF], [0xE6, 0xE9, 0xEF]);
    if response.has_focus() {
        painter.rect_stroke(top.shrink(2.0), shape.radius * 0.7, egui::Stroke::new(2.0, color(CASE)), egui::StrokeKind::Inside);
    }
    (response, top)
}

/// The one thing to do in this window: a key the size of the window.
pub fn big_key(ui: &mut Ui, held_down: bool, number: &str, label: &str) -> Response {
    let area = Rect::from_center_size(pos2(WIDTH / 2.0, 132.0), vec2(240.0, 232.0));
    let (response, top) = key(ui, Id::unique("big key"), area, &BIG, held_down);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{number} {label}")));
    ui.painter().text(top.left_top() + vec2(22.0, 10.0), Align2::LEFT_TOP, number, FontId::new(118.0, digits()), color(INK));
    ui.painter().text(top.left_bottom() + vec2(26.0, -18.0), Align2::LEFT_BOTTOM, label, FontId::proportional(20.0), color(INK));
    response
}

pub fn small_key(ui: &mut Ui, group: &str, left: f32, top: f32, width: f32, text: &str, held_down: bool) -> Response {
    let area = Rect::from_min_size(pos2(left, top), vec2(width, 54.0));
    let (response, top) = key(ui, Id::unique((group, text)), area, &SMALL, held_down);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, held_down, text));
    ui.painter().text(top.center(), Align2::CENTER_CENTER, text, FontId::proportional(16.0), color(INK));
    response
}

/// Printing on the case that can be clicked. It only brightens under the pointer: a frame would flash up each time the pointer crosses it on its way to the key.
fn text_button(ui: &mut Ui, area: Rect, text: &str, size: f32, resting: Rgb, enabled: bool) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let mut response = ui.interact(area, Id::unique(("text button", area.center().x as i32, area.center().y as i32)), sense);
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    let bright = ui.ctx().animate_bool_with_time(response.id, enabled && (response.hovered() || response.has_focus()), 0.12);
    let shade = if enabled { mix(resting, [0xFF; 3], bright) } else { mix(CASE, SOFT, 0.35) };
    ui.painter().text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), color(shade));
    if response.has_focus() {
        ui.painter().rect_stroke(area, 8, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
    }
    response.clicked()
}

pub fn step_button(ui: &mut Ui, x: f32, sign: &str, enabled: bool) -> bool {
    text_button(ui, Rect::from_center_size(pos2(x, 124.0), vec2(48.0, 72.0)), sign, 34.0, SOFT, enabled)
}

pub fn bottom_button(ui: &mut Ui, text: &str) -> bool {
    text_button(ui, Rect::from_center_size(pos2(WIDTH / 2.0, HEIGHT - 32.0), vec2(120.0, 36.0)), text, 16.0, SOFT, true)
}

/// In the place of `bottom_button`, but bright from the start: there are only seconds to find it.
pub fn cancel_button(ui: &mut Ui, text: &str) -> bool {
    text_button(ui, Rect::from_center_size(pos2(WIDTH / 2.0, HEIGHT - 32.0), vec2(120.0, 36.0)), text, 20.0, [0xFF; 3], true)
}

pub fn caption(ui: &Ui, text: &str) {
    ui.painter().text(pos2(WIDTH / 2.0, 284.0), Align2::CENTER_CENTER, text, FontId::proportional(18.0), Color32::WHITE);
}

pub fn small_caption(ui: &Ui, text: &str) {
    ui.painter().text(pos2(WIDTH / 2.0, 308.0), Align2::CENTER_CENTER, text, FontId::proportional(15.0), color(SOFT));
}

pub fn line(ui: &Ui, y: f32, text: &str, size: f32, color: Color32) {
    ui.painter().text(pos2(MARGIN, y), Align2::LEFT_CENTER, text, FontId::proportional(size), color);
}

/// egui fills shapes with one colour only, so the shading is a mesh laid over a plain rectangle, whose smooth edge stays visible.
fn shaded_rect(painter: &egui::Painter, area: Rect, radius: f32, top: Rgb, bottom: Rgb) {
    painter.rect_filled(area, radius, color(mix(top, bottom, 0.5)));
    let area = area.shrink(0.5);
    let shade = |point: Pos2| color(mix(top, bottom, (point.y - area.top()) / area.height()));
    let corners = area.shrink(radius);
    let quarters = [(corners.right_bottom(), 0.0), (corners.left_bottom(), 90.0), (corners.left_top(), 180.0), (corners.right_top(), 270.0_f32)];

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(area.center(), shade(area.center()));
    for (center, start) in quarters {
        for step in 0..=12_u8 {
            let point = center + radius * egui::Vec2::angled((start + 7.5 * f32::from(step)).to_radians());
            mesh.colored_vertex(point, shade(point));
        }
    }
    let rim = mesh.vertices.len() as u32 - 1;
    for i in 0..rim {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % rim);
    }
    painter.add(mesh);
}

pub fn set_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("text".into(), egui::FontData::from_static(TEXT_FONT).into());
    fonts.font_data.insert("digits".into(), egui::FontData::from_static(DIGITS_FONT).into());
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "text".into());
    fonts.families.insert(digits(), vec!["digits".into()]);
    // Unused, but egui insists on a font for it.
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "text".into());
    ctx.set_fonts(fonts);
}

fn digits() -> FontFamily {
    FontFamily::Name("digits".into())
}

pub fn color([red, green, blue]: Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}
