// device fronts drawn from their real size in millimetres, the screen is black with the boot logo
use eframe::egui::{self, epaint::Vertex, pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::theme::mix;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metal {
    Chrome,
    Silver,
    Steel,
    Titanium,
    // the colored polycarbonate shell of the 5c
    Blue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Top {
    // an earpiece, on phones with a forehead
    Speaker,
    // only the camera dot, on ipads and ipods
    Camera,
    Notch,
    Island,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chassis {
    pub body: Vec2,
    pub corner: f32,
    pub screen: Vec2,
    pub screen_corner: f32,
    // diameter, none on full screen devices
    pub home: Option<f32>,
    pub top: Top,
    pub metal: Metal,
}

const fn classic(body: (f32, f32), corner: f32, screen: (f32, f32), home: f32, top: Top, metal: Metal) -> Chassis {
    Chassis {
        body: Vec2 { x: body.0, y: body.1 },
        corner,
        screen: Vec2 { x: screen.0, y: screen.1 },
        screen_corner: 0.4,
        home: Some(home),
        top,
        metal,
    }
}

const fn full(body: (f32, f32), corner: f32, screen: (f32, f32), screen_corner: f32, top: Top, metal: Metal) -> Chassis {
    Chassis {
        body: Vec2 { x: body.0, y: body.1 },
        corner,
        screen: Vec2 { x: screen.0, y: screen.1 },
        screen_corner,
        home: None,
        top,
        metal,
    }
}

use Metal::{Blue, Chrome, Silver, Steel, Titanium};
use Top::{Camera, Island, Notch, Speaker};

const IPHONE_2G: Chassis = classic((61.0, 115.0), 10.0, (49.6, 74.4), 10.8, Speaker, Silver);
const IPHONE_3G: Chassis = classic((62.1, 115.5), 10.6, (49.6, 74.4), 10.8, Speaker, Chrome);
const IPHONE_4: Chassis = classic((58.6, 115.2), 8.0, (49.6, 74.4), 10.8, Speaker, Steel);
const IPHONE_5: Chassis = classic((58.6, 123.8), 8.4, (50.0, 88.6), 10.6, Speaker, Silver);
const IPHONE_5C: Chassis = classic((59.2, 124.4), 9.2, (50.0, 88.6), 10.6, Speaker, Blue);
const IPHONE_6: Chassis = classic((67.1, 138.1), 10.4, (58.5, 104.1), 11.0, Speaker, Silver);
const IPHONE_6_PLUS: Chassis = classic((77.9, 158.1), 11.0, (68.4, 121.6), 11.0, Speaker, Silver);
const IPHONE_X: Chassis = full((70.9, 143.6), 12.0, (62.3, 135.0), 8.0, Notch, Steel);
const IPHONE_XR: Chassis = full((75.7, 150.9), 12.0, (64.6, 139.8), 7.2, Notch, Silver);
const IPHONE_XS_MAX: Chassis = full((77.4, 157.5), 12.6, (68.9, 149.1), 8.4, Notch, Steel);
const IPHONE_MINI: Chassis = full((64.2, 131.5), 11.0, (57.7, 125.0), 7.8, Notch, Silver);
const IPHONE_12: Chassis = full((71.5, 146.7), 11.6, (64.6, 139.8), 8.2, Notch, Silver);
const IPHONE_12_MAX: Chassis = full((78.1, 160.8), 12.4, (71.2, 154.1), 9.0, Notch, Steel);
const IPHONE_ISLAND: Chassis = full((71.6, 147.6), 12.2, (65.1, 141.1), 9.4, Island, Steel);
const IPHONE_ISLAND_MAX: Chassis = full((77.6, 160.7), 13.0, (71.2, 154.3), 10.0, Island, Steel);
const IPHONE_16_PRO: Chassis = full((71.5, 149.6), 12.6, (66.6, 144.8), 10.4, Island, Titanium);
const IPHONE_16_PRO_MAX: Chassis = full((77.6, 163.0), 13.4, (72.8, 158.4), 11.0, Island, Titanium);

const IPOD_1: Chassis = classic((61.8, 110.0), 9.6, (49.6, 74.4), 10.6, Camera, Chrome);
const IPOD_4: Chassis = classic((58.9, 111.0), 8.6, (49.4, 74.1), 10.6, Camera, Chrome);
const IPOD_5: Chassis = classic((58.6, 123.4), 9.0, (50.0, 88.6), 10.4, Camera, Silver);

const IPAD_1: Chassis = classic((189.7, 242.8), 12.0, (148.0, 197.3), 11.0, Camera, Silver);
const IPAD_2: Chassis = classic((185.7, 241.2), 11.0, (148.0, 197.3), 11.0, Camera, Silver);
const IPAD_AIR: Chassis = classic((169.5, 240.0), 11.0, (148.0, 197.3), 11.0, Camera, Silver);
const IPAD_10_2: Chassis = classic((174.1, 250.6), 11.0, (155.5, 207.4), 11.0, Camera, Silver);
const IPAD_MINI: Chassis = classic((134.7, 200.0), 10.0, (120.0, 160.0), 10.0, Camera, Silver);
const IPAD_MINI_4: Chassis = classic((134.8, 203.2), 10.0, (120.0, 160.0), 10.0, Camera, Silver);
const IPAD_PRO_12_HOME: Chassis = classic((220.6, 305.7), 12.0, (196.6, 262.2), 11.0, Camera, Silver);
const IPAD_10: Chassis = full((179.5, 248.6), 14.0, (157.8, 227.0), 6.4, Camera, Silver);
const IPAD_AIR_4: Chassis = full((178.5, 247.6), 13.0, (157.8, 227.0), 6.4, Camera, Silver);
const IPAD_MINI_6: Chassis = full((134.8, 195.4), 12.0, (116.0, 176.6), 7.6, Camera, Silver);
const IPAD_PRO_11: Chassis = full((178.5, 247.6), 13.0, (160.5, 229.8), 6.4, Camera, Titanium);
const IPAD_PRO_12: Chassis = full((214.9, 280.6), 13.0, (197.0, 263.0), 6.4, Camera, Titanium);

// none means there is no picture for the product, the window says so
pub fn chassis(product: &str) -> Option<Chassis> {
    let (family, numbers) = product.split_at(product.find(|c: char| c.is_ascii_digit())?);
    let (major, minor) = numbers.split_once(',')?;
    let found = match (family, major.parse::<u16>().ok()?, minor.parse::<u16>().ok()?) {
        ("iPhone", 1, 1) => IPHONE_2G,
        ("iPhone", 1, 2) | ("iPhone", 2, 1) => IPHONE_3G,
        ("iPhone", 3 | 4, _) => IPHONE_4,
        ("iPhone", 5, 1 | 2) | ("iPhone", 6, _) | ("iPhone", 8, 4) => IPHONE_5,
        ("iPhone", 5, 3 | 4) => IPHONE_5C,
        ("iPhone", 7, 2) | ("iPhone", 8, 1) | ("iPhone", 9, 1 | 3) => IPHONE_6,
        ("iPhone", 10, 1 | 4) | ("iPhone", 12, 8) | ("iPhone", 14, 6) => IPHONE_6,
        ("iPhone", 7, 1) | ("iPhone", 8, 2) | ("iPhone", 9, 2 | 4) | ("iPhone", 10, 2 | 5) => IPHONE_6_PLUS,
        ("iPhone", 10, 3 | 6) | ("iPhone", 11, 2) | ("iPhone", 12, 3) => IPHONE_X,
        ("iPhone", 11, 8) | ("iPhone", 12, 1) => IPHONE_XR,
        ("iPhone", 11, 4 | 6) | ("iPhone", 12, 5) => IPHONE_XS_MAX,
        ("iPhone", 13, 1) | ("iPhone", 14, 4) => IPHONE_MINI,
        ("iPhone", 13, 2 | 3) | ("iPhone", 14, 2 | 5 | 7) | ("iPhone", 17, 5) => IPHONE_12,
        ("iPhone", 13, 4) | ("iPhone", 14, 3 | 8) => IPHONE_12_MAX,
        ("iPhone", 15, 2 | 4) | ("iPhone", 16, 1) | ("iPhone", 17, 3) => IPHONE_ISLAND,
        ("iPhone", 15, 3 | 5) | ("iPhone", 16, 2) | ("iPhone", 17, 4) => IPHONE_ISLAND_MAX,
        ("iPhone", 17, 1) => IPHONE_16_PRO,
        ("iPhone", 17, 2) => IPHONE_16_PRO_MAX,
        ("iPod", 1..=3, 1) => IPOD_1,
        ("iPod", 4, 1) => IPOD_4,
        ("iPod", 5 | 7 | 9, 1) => IPOD_5,
        ("iPad", 1, 1) => IPAD_1,
        ("iPad", 2, 1..=4) | ("iPad", 3, 1..=6) => IPAD_2,
        ("iPad", 2, 5..=7) | ("iPad", 4, 4..=9) => IPAD_MINI,
        ("iPad", 5, 1 | 2) | ("iPad", 11, 1 | 2) => IPAD_MINI_4,
        ("iPad", 4, 1..=3) | ("iPad", 5, 3 | 4) | ("iPad", 6, 3 | 4 | 11 | 12) | ("iPad", 7, 5 | 6) => IPAD_AIR,
        ("iPad", 7, 3 | 4 | 11 | 12) | ("iPad", 11, 3 | 4 | 6 | 7) | ("iPad", 12, 1 | 2) => IPAD_10_2,
        ("iPad", 6, 7 | 8) | ("iPad", 7, 1 | 2) => IPAD_PRO_12_HOME,
        ("iPad", 8, 1..=4 | 9 | 10) => IPAD_PRO_11,
        ("iPad", 8, 5..=8 | 11 | 12) => IPAD_PRO_12,
        ("iPad", 13, 1 | 2 | 16 | 17) => IPAD_AIR_4,
        ("iPad", 13, 18 | 19) => IPAD_10,
        ("iPad", 14, 1 | 2) | ("iPad", 16, 1 | 2) => IPAD_MINI_6,
        _ => return None,
    };
    Some(found)
}

// one product for every distinct front, shown in turn while nothing is connected
pub fn showcase() -> &'static [&'static str] {
    &[
        "iPhone1,1", "iPad1,1", "iPhone2,1", "iPod1,1", "iPhone3,1", "iPad2,1", "iPod4,1", "iPhone5,2", "iPad2,5",
        "iPhone5,3", "iPod5,1", "iPhone7,2", "iPad4,1", "iPhone7,1", "iPad6,7", "iPhone10,3", "iPad7,11",
        "iPhone11,8", "iPad5,1", "iPhone11,4", "iPad8,1", "iPhone13,1", "iPad13,1", "iPhone13,2", "iPad14,1",
        "iPhone13,4", "iPad13,18", "iPhone15,2", "iPad8,5", "iPhone15,3", "iPhone17,1", "iPhone17,2",
    ]
}

fn rounded(rect: Rect, radius: f32) -> Vec<Pos2> {
    const STEPS: usize = 10;
    let radius = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
    let corners = [
        (rect.right_top() + vec2(-radius, radius), -0.25),
        (rect.right_bottom() + vec2(-radius, -radius), 0.0),
        (rect.left_bottom() + vec2(radius, -radius), 0.25),
        (rect.left_top() + vec2(radius, radius), 0.5),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    for (center, turn) in corners {
        for step in 0..=STEPS {
            let angle = (turn + 0.25 * step as f32 / STEPS as f32) * std::f32::consts::TAU;
            points.push(center + vec2(angle.cos(), angle.sin()) * radius);
        }
    }
    points
}

// a fan from a point that sees the whole outline, with a thin line to smooth the edge
fn fill(painter: &Painter, center: Pos2, points: Vec<Pos2>, color: impl Fn(Pos2) -> Color32) {
    let mut mesh = Mesh::default();
    let vertex = |pos| Vertex { pos, uv: egui::epaint::WHITE_UV, color: color(pos) };
    mesh.vertices.push(vertex(center));
    mesh.vertices.extend(points.iter().map(|p| vertex(*p)));
    for i in 0..points.len() as u32 {
        mesh.indices.extend([0, i + 1, (i + 1) % points.len() as u32 + 1]);
    }
    painter.add(Shape::mesh(mesh));
    let edge = color(center);
    if edge.is_opaque() {
        painter.add(Shape::closed_line(points, Stroke::new(0.8, edge)));
    }
}

fn flat(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    fill(painter, rect.center(), rounded(rect, radius), |_| color);
}


// apple drew a glossy silver logo on boot up to ios 6 and a flat white one since ios 7
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    Gloss,
    Flat,
}

const GLOSS: &[u8] = include_bytes!("../assets/boot-gloss.png");
const FLAT: &[u8] = include_bytes!("../assets/boot-flat.png");

// the version a device reports, or the last one it can run when it reports none
pub fn boot_of(product: &str, version: &str) -> Boot {
    let major = |text: &str| text.split('.').next().and_then(|part| part.parse::<u32>().ok());
    let found = major(version).or_else(|| {
        rik::device::latest_image(product)
            .or_else(|| rik::device::use_image(product))
            .and_then(|(version, _)| major(version))
    });
    match found {
        Some(major) if major < 7 => Boot::Gloss,
        _ => Boot::Flat,
    }
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn texture(ctx: &egui::Context, boot: Boot) -> Option<egui::TextureHandle> {
    let (name, bytes) = match boot {
        Boot::Gloss => ("boot-gloss", GLOSS),
        Boot::Flat => ("boot-flat", FLAT),
    };
    let id = egui::Id::unique(name);
    if let Some(found) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(found);
    }
    // the thumbnail draws the logo at a fraction of its size
    let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    let loaded = ctx.load_texture(name, decode(bytes)?, options);
    ctx.data_mut(|data| data.insert_temp(id, loaded.clone()));
    Some(loaded)
}

// light is 0 to 1, the logo comes up from black
fn logo(painter: &Painter, center: Pos2, height: f32, kind: Boot, light: f32) {
    let Some(texture) = texture(painter.ctx(), kind) else {
        return;
    };
    let size = texture.size_vec2();
    let rect = Rect::from_center_size(center, vec2(height * size.x / size.y, height));
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), rect, uv, mix(Color32::BLACK, Color32::WHITE, light));
}

fn shades(metal: Metal) -> [Color32; 3] {
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let values = match metal {
        Metal::Chrome => [0xfafafb, 0x6f757e, 0xdfe2e6],
        Metal::Silver => [0xeceef1, 0x9aa0a9, 0xc9cdd3],
        Metal::Steel => [0xd8dbe0, 0x565b63, 0xb4b9c0],
        Metal::Titanium => [0xbdb6ab, 0x6b655d, 0xa49d93],
        Metal::Blue => [0x8fd3f4, 0x2a7fb8, 0x5fb4e4],
    };
    values.map(rgb)
}

// width and height of the drawing in millimetres, with the buttons that stand out of the body
fn extent(chassis: &Chassis) -> Vec2 {
    chassis.body + vec2(2.8, 2.8)
}

// draws the front as large as area allows; boot is 0 to 1 and lights the logo
pub fn paint(painter: &Painter, area: Rect, chassis: &Chassis, kind: Boot, boot: f32) {
    let scale = (area.size() / extent(chassis)).min_elem();
    if scale <= 0.0 {
        return;
    }
    let body = Rect::from_center_size(area.center(), chassis.body * scale);
    let mm = |v: f32| v * scale;
    let [light, shadow, middle] = shades(chassis.metal);
    let tablet = chassis.body.x > 100.0;

    // sleep on the top edge, volume on the left
    let button = |rect: Rect| flat(painter, rect, mm(0.6), mix(middle, shadow, 0.25));
    let sleep_right = if tablet { body.right() - mm(16.0) } else { body.right() - mm(10.0) };
    button(Rect::from_min_max(pos2(sleep_right - mm(if tablet { 13.0 } else { 10.0 }), body.top() - mm(1.3)), pos2(sleep_right, body.top() + mm(1.0))));
    for step in 0..2 {
        let top = body.top() + chassis.body.y * scale * (0.2 + 0.085 * step as f32);
        let left = if tablet { body.right() - mm(1.0) } else { body.left() - mm(1.3) };
        button(Rect::from_min_size(pos2(left, top), vec2(mm(2.3), chassis.body.y * scale * 0.065)));
    }

    // the metal rim lit from the upper left, then the black glass
    let glint = move |p: Pos2| {
        let t = ((p.x - body.left()) / body.width() + (p.y - body.top()) / body.height()) / 2.0;
        if t < 0.5 {
            mix(light, shadow, t * 2.0)
        } else {
            mix(shadow, middle, (t - 0.5) * 2.0)
        }
    };
    fill(painter, body.center(), rounded(body, mm(chassis.corner)), glint);
    let rim = if chassis.home.is_some() { 1.1 } else { 0.9 };
    let front = body.shrink(mm(rim));
    let ink = |p: Pos2| mix(Color32::from_rgb(36, 38, 42), Color32::from_rgb(2, 2, 3), (p.y - front.top()) / front.height());
    fill(painter, front.center(), rounded(front, mm(chassis.corner - rim)), ink);

    // the panel sits a little low on phones whose forehead holds the earpiece
    let screen = Rect::from_center_size(body.center(), chassis.screen * scale);
    flat(painter, screen.expand(mm(0.35)), mm(chassis.screen_corner + 0.3), Color32::from_rgb(34, 36, 40));
    flat(painter, screen, mm(chassis.screen_corner), Color32::BLACK);
    let size = screen.width() * if tablet { 0.17 } else { 0.24 };
    logo(painter, screen.center(), size * (0.9 + 0.1 * boot), kind, boot);

    let grille = Color32::from_rgb(52, 55, 62);
    let lens = |center: Pos2| {
        painter.circle_filled(center, mm(1.2), Color32::from_rgb(40, 43, 50));
        painter.circle_filled(center, mm(0.75), Color32::from_rgb(6, 8, 14));
        painter.circle_filled(center - vec2(mm(0.25), mm(0.25)), mm(0.25), Color32::from_rgb(46, 76, 118));
    };
    let above = (body.top() + screen.top()) / 2.0;
    match chassis.top {
        Top::Speaker => {
            flat(painter, Rect::from_center_size(pos2(body.center().x, above), vec2(mm(11.0), mm(1.7))), mm(0.85), grille);
            lens(pos2(body.center().x - mm(10.0), above));
        }
        Top::Camera => lens(pos2(body.center().x, above)),
        Top::Notch => {
            let width = chassis.screen.x * 0.52;
            let notch = Rect::from_min_size(pos2(body.center().x - mm(width) / 2.0, screen.top() - mm(3.0)), vec2(mm(width), mm(8.6)));
            flat(painter, notch, mm(4.0), Color32::from_rgb(2, 2, 3));
            flat(painter, Rect::from_center_size(pos2(body.center().x, screen.top() + mm(1.6)), vec2(mm(9.0), mm(1.3))), mm(0.65), grille);
            lens(pos2(body.center().x + mm(width * 0.3), screen.top() + mm(2.4)));
        }
        Top::Island => {
            let island = Rect::from_center_size(pos2(body.center().x, screen.top() + mm(6.0)), vec2(mm(20.0), mm(6.2)));
            flat(painter, island, mm(3.1), Color32::from_rgb(20, 22, 27));
            lens(pos2(island.right() - mm(3.4), island.center().y));
        }
    }

    if let Some(diameter) = chassis.home {
        let center = pos2(body.center().x, (screen.bottom() + body.bottom()) / 2.0);
        let radius = mm(diameter) / 2.0;
        painter.circle_filled(center, radius, Color32::from_rgb(66, 70, 77));
        painter.circle_filled(center, radius - mm(0.4), Color32::from_rgb(10, 11, 13));
        // the rounded square printed on the button
        let glyph = Rect::from_center_size(center, Vec2::splat(radius * 0.66));
        painter.add(Shape::closed_line(rounded(glyph, radius * 0.18), Stroke::new(mm(0.35).max(1.0), Color32::from_rgb(130, 135, 144))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_follows_the_ios_version() {
        assert_eq!(boot_of("iPhone3,1", "6.1.3"), Boot::Gloss);
        assert_eq!(boot_of("iPhone3,1", "7.1.2"), Boot::Flat);
        assert_eq!(boot_of("iPhone1,1", "Unknown"), Boot::Gloss);
        assert_eq!(boot_of("iPhone10,6", ""), Boot::Flat);
    }

    #[test]
    fn both_logos_decode_with_a_transparent_corner() {
        for bytes in [GLOSS, FLAT] {
            let image = decode(bytes).unwrap();
            assert_eq!(image.pixels[0].a(), 0);
        }
    }

    #[test]
    fn every_known_phone_tablet_and_player_has_a_picture() {
        for (product, name) in rik::device_db::NAMES {
            assert_eq!(chassis(product).is_some(), !product.starts_with("AppleTV"), "{product} {name}");
        }
    }

    #[test]
    fn unknown_products_have_none() {
        for product in ["", "iPhone", "iPhone99,1", "iPad2,99", "Watch1,1", "AppleTV5,3", "iPhone5,x"] {
            assert!(chassis(product).is_none(), "{product}");
        }
    }

    #[test]
    fn screens_fit_inside_their_bodies_and_the_showcase_is_drawable() {
        for product in showcase() {
            let found = chassis(product).expect(product);
            assert!(found.screen.x < found.body.x && found.screen.y < found.body.y, "{product}");
            let below = (found.body.y - found.screen.y) / 2.0;
            assert!(found.home.is_none_or(|diameter| diameter < below), "{product}: {below}");
        }
    }
}
