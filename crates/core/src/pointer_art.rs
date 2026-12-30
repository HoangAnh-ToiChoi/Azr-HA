//! Azr's own macOS-style pointers, drawn from shapes on a 32 x 32 grid at any
//! size and packed the way Windows loads pointers (.cur data, .ani file).

use crate::pointer::PointerColor;

type P = (f32, f32);
type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Arrow,
    Text,
    Busy,
    Cross,
    Up,
    SizeNwse,
    SizeNesw,
    SizeWe,
    SizeNs,
    Move,
    No,
    Hand,
    Working,
    Help,
    Pen,
    Location,
    Person,
    /// Over something that can be picked up, and while it is carried. Windows
    /// has no such pointers; Azr shows them on its own windows.
    Open,
    Fist,
}

impl Kind {
    pub const ALL: [Self; 17] = [
        Self::Arrow,
        Self::Text,
        Self::Busy,
        Self::Cross,
        Self::Up,
        Self::SizeNwse,
        Self::SizeNesw,
        Self::SizeWe,
        Self::SizeNs,
        Self::Move,
        Self::No,
        Self::Hand,
        Self::Working,
        Self::Help,
        Self::Pen,
        Self::Location,
        Self::Person,
    ];

    pub const OWN: [Self; 2] = [Self::Open, Self::Fist];

    /// Windows' number of the system pointer this one replaces (OCR_*).
    pub fn system_id(self) -> u32 {
        match self {
            Self::Arrow => 32512,
            Self::Text => 32513,
            Self::Busy => 32514,
            Self::Cross => 32515,
            Self::Up => 32516,
            Self::SizeNwse => 32642,
            Self::SizeNesw => 32643,
            Self::SizeWe => 32644,
            Self::SizeNs => 32645,
            Self::Move => 32646,
            Self::No => 32648,
            Self::Hand => 32649,
            Self::Working => 32650,
            Self::Help => 32651,
            // Not in the documentation of SetSystemCursor, but taken by it
            // and undone by SPI_SETCURSORS (tried on Windows 11).
            Self::Pen => 32631,
            Self::Location => 32671,
            Self::Person => 32672,
            Self::Open | Self::Fist => 0,
        }
    }

    pub fn animated(self) -> bool {
        matches!(self, Self::Busy | Self::Working)
    }

    /// The clicking point on the 32 grid.
    fn hot(self) -> P {
        match self {
            Self::Arrow => (7.15, 4.3),
            Self::No | Self::Working => SMALL_ARROW,
            Self::Hand => HAND_TIP,
            Self::Location | Self::Person => SMALL_HAND,
            Self::Up => (25.0, 4.0),
            Self::Pen => PEN_TIP,
            _ => (16.0, 16.0),
        }
    }
}

enum Shape {
    Poly(Vec<P>),
    /// A line with round ends: from, to, half width.
    Bar(P, P, f32),
}

enum Layer {
    /// Shapes, how far they are grown, colour.
    Ink(Vec<Shape>, f32, Rgb),
    /// Turning wheel: centre, radius, turn in radians, its colours.
    Wheel(P, f32, f32, &'static [Rgb]),
}

/// The shapes fill the grid; drawn at this share they are as big as Windows'
/// own pointers. Bigger, with a thick rim, they looked laid on top of the page.
const FIT: f32 = 0.78;
/// Rim around a pointer, on the grid.
const RIM: f32 = 1.0;
/// How far the arrows are grown past their corners, which rounds them.
const ROUND: f32 = 1.0;
/// Half the thickness of the text pointer.
const BEAM: f32 = 0.96;
/// Rim of the arrow and of the text pointer, thinner than the others'.
const THIN_RIM: f32 = 0.7;
const HEAD_ROUND: f32 = 0.7;
const FRAMES: usize = 24;
/// Sixtieths of a second each frame stays: one turn in 1.2 s.
const FRAME_TICKS: u32 = 3;
/// Where the tip of the smaller arrow and hand go, to leave room for a badge.
const SMALL_ARROW: P = (6.0, 3.6);
const SMALL_HAND: P = (11.0, 4.2);
const HAND_TIP: P = (13.0, 4.0);
const PEN_TIP: P = (6.4, 25.6);
const BADGE: P = (20.5, 21.0);
const RED: Rgb = [229, 53, 43];
const WHITE: Rgb = [255; 3];
const DARK: Rgb = [11, 11, 12];
const GREY: Rgb = [206, 207, 211];
const BLUE: Rgb = [46, 140, 247];
const BALL: [Rgb; 4] = [
    [44, 108, 230],
    [120, 205, 252],
    [44, 108, 230],
    [92, 186, 250],
];
const RAINBOW: [Rgb; 8] = [
    [255, 91, 79],
    [255, 159, 46],
    [255, 217, 59],
    [79, 209, 90],
    [53, 184, 245],
    [74, 108, 247],
    [165, 87, 234],
    [240, 85, 159],
];

fn segment(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Distance to the edge, negative inside.
fn distance(shape: &Shape, p: P) -> f32 {
    match shape {
        Shape::Bar(a, b, r) => segment(p, *a, *b) - r,
        Shape::Poly(points) => {
            let (mut near, mut inside) = (f32::MAX, false);
            let mut from = points[points.len() - 1];
            for &to in points {
                near = near.min(segment(p, from, to));
                if (from.1 > p.1) != (to.1 > p.1)
                    && p.0 < (to.0 - from.0) * (p.1 - from.1) / (to.1 - from.1) + from.0
                {
                    inside = !inside;
                }
                from = to;
            }
            if inside {
                -near
            } else {
                near
            }
        }
    }
}

fn curve(path: &mut Vec<P>, c1: P, c2: P, to: P) {
    let from = path[path.len() - 1];
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        path.push((
            a * from.0 + b * c1.0 + c * c2.0 + d * to.0,
            a * from.1 + b * c1.1 + c * c2.1 + d * to.1,
        ));
    }
}

fn turned(points: &[P], degrees: f32) -> Shape {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Shape::Poly(
        points
            .iter()
            .map(|p| {
                let (x, y) = (p.0 - 16.0, p.1 - 16.0);
                (16.0 + x * cos - y * sin, 16.0 + x * sin + y * cos)
            })
            .collect(),
    )
}

/// The shapes made `k` times as big, with the point `from` moved to `to`.
fn resized(shapes: Vec<Shape>, k: f32, from: P, to: P) -> Vec<Shape> {
    let at = |p: P| (to.0 + (p.0 - from.0) * k, to.1 + (p.1 - from.1) * k);
    shapes
        .into_iter()
        .map(|s| match s {
            Shape::Poly(points) => Shape::Poly(points.into_iter().map(at).collect()),
            Shape::Bar(a, b, r) => Shape::Bar(at(a), at(b), r * k),
        })
        .collect()
}

/// Drawn grown by `ROUND`, which is what rounds its corners.
fn arrow() -> Vec<Shape> {
    vec![Shape::Poly(vec![
        (8.0, 5.6),
        (8.0, 22.6),
        (12.1, 19.2),
        (15.9, 27.6),
        (18.1, 26.6),
        (14.4, 18.2),
        (19.9, 17.8),
    ])]
}

/// The fingers stand a hair apart, so the rim shows between them.
fn hand() -> Vec<Shape> {
    let mut palm = vec![(26.75, 16.0), (11.1, 16.0), (11.0, 23.0)];
    curve(&mut palm, (13.2, 27.4), (16.0, 29.0), (19.4, 29.0));
    curve(&mut palm, (24.2, 29.0), (26.75, 25.6), (26.75, 21.0));
    vec![
        Shape::Poly(palm),
        Shape::Bar((13.0, 5.9), (13.0, 18.0), 1.9),
        Shape::Bar((17.3, 13.0), (17.3, 18.0), 1.9),
        Shape::Bar((21.4, 13.8), (21.4, 18.0), 1.75),
        Shape::Bar((25.1, 15.2), (25.1, 20.0), 1.65),
        Shape::Bar((7.6, 15.8), (11.6, 22.6), 1.95),
    ]
}

fn open_hand() -> Vec<Shape> {
    let mut palm = vec![(9.0, 20.6), (11.5, 16.5), (24.8, 16.5)];
    curve(&mut palm, (25.2, 23.5), (22.2, 27.8), (16.8, 27.8));
    curve(&mut palm, (13.2, 27.8), (11.0, 25.0), (9.0, 20.6));
    vec![
        Shape::Poly(palm),
        Shape::Bar((6.6, 13.5), (10.4, 20.1), 1.8),
        Shape::Bar((11.5, 7.4), (13.2, 17.7), 1.8),
        Shape::Bar((16.5, 5.4), (16.9, 16.8), 1.8),
        Shape::Bar((21.4, 6.3), (20.5, 16.8), 1.8),
        Shape::Bar((25.8, 10.1), (23.3, 19.3), 1.7),
    ]
}

fn fist() -> Vec<Shape> {
    let mut palm = vec![(7.3, 16.0), (9.0, 14.0), (24.9, 14.0)];
    curve(&mut palm, (25.5, 20.5), (23.0, 24.8), (16.5, 24.8));
    curve(&mut palm, (11.3, 24.8), (8.0, 21.5), (7.3, 16.0));
    vec![
        Shape::Poly(palm),
        Shape::Bar((9.1, 14.9), (11.0, 18.0), 1.8),
        Shape::Bar((12.7, 10.4), (12.9, 16.0), 1.75),
        Shape::Bar((16.4, 9.8), (16.4, 16.0), 1.75),
        Shape::Bar((20.0, 10.4), (19.9, 16.0), 1.7),
        Shape::Bar((23.3, 11.9), (22.9, 17.0), 1.6),
    ]
}

/// The three lines on the back of each hand: left one, first and last row.
fn folds(left: f32, top: f32, end: f32) -> Vec<Shape> {
    [0.0, 3.0, 6.0]
        .map(|x| Shape::Bar((left + x, top), (left + x, end), 0.5))
        .into()
}

/// The text pointer of macOS: a stem whose ends part and curl outwards.
/// `px` is one pixel on the grid: the stem is a whole, odd number of them wide,
/// so its middle pixel clicks and its edges stay sharp.
fn beam(px: f32) -> Vec<Shape> {
    let wide = 2.0 * BEAM / px;
    let half = if wide < 2.0 {
        BEAM
    } else {
        (((wide - 1.0) / 2.0).round() + 0.5) * px
    };
    let mut shapes = vec![Shape::Bar((16.0, 7.6), (16.0, 24.4), half)];
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let at = |dx: f32, dy: f32| (16.0 + x * dx, 16.0 + y * dy);
        let mut foot = vec![at(0.0, 8.0)];
        curve(&mut foot, at(0.2, 9.6), at(1.6, 10.5), at(4.2, 10.5));
        shapes.extend(foot.windows(2).map(|w| Shape::Bar(w[0], w[1], half)));
    }
    shapes
}

/// The text pointer's outline, in whole pixels so that it is dark all through.
fn beam_rim(px: f32) -> f32 {
    (THIN_RIM / px).round().max(1.0) * px
}

/// Upper head of the resize pointers; the lower one is it turned round.
const HEAD: [P; 3] = [(16.0, 6.0), (20.0, 10.6), (12.0, 10.6)];
/// The four heads of the move pointer are smaller, or they run together.
const MOVE_HEAD: [P; 3] = [(16.0, 5.0), (18.9, 8.8), (13.1, 8.8)];
/// The line between the two heads.
const SHAFT: [P; 4] = [(15.6, 8.5), (16.4, 8.5), (16.4, 23.5), (15.6, 23.5)];

/// Two heads pointing apart on one line, turned by `degrees`.
fn resize(head: &[P], degrees: f32) -> Vec<Shape> {
    vec![
        turned(head, degrees),
        turned(head, degrees + 180.0),
        turned(&SHAFT, degrees),
    ]
}

/// The arrow leaning the other way.
fn up() -> Vec<Shape> {
    let mut shapes = arrow();
    for shape in &mut shapes {
        if let Shape::Poly(points) = shape {
            points.iter_mut().for_each(|p| p.0 = 32.0 - p.0);
        }
    }
    shapes
}

/// A point of the pen: `along` it from the tip and `aside` of its middle.
fn on_pen(along: f32, aside: f32) -> P {
    let k = std::f32::consts::FRAC_1_SQRT_2;
    (
        PEN_TIP.0 + (along + aside) * k,
        PEN_TIP.1 + (aside - along) * k,
    )
}

fn pen() -> Vec<Shape> {
    vec![Shape::Poly(vec![
        on_pen(0.0, 0.0),
        on_pen(6.5, 3.1),
        on_pen(25.5, 3.1),
        on_pen(25.5, -3.1),
        on_pen(6.5, -3.1),
    ])]
}

fn question_mark() -> Vec<Shape> {
    let hook: Vec<P> = (0..=9)
        .map(|i| {
            let a = (180.0 + i as f32 * 30.0).to_radians();
            (16.0 + 4.3 * a.cos(), 9.8 + 4.3 * a.sin())
        })
        .collect();
    let mut mark: Vec<Shape> = hook
        .windows(2)
        .map(|w| Shape::Bar(w[0], w[1], 1.5))
        .collect();
    mark.push(Shape::Bar((16.0, 14.1), (16.0, 17.6), 1.5));
    mark.extend(dot((16.0, 23.4), 1.9));
    mark
}

fn pin() -> Vec<Shape> {
    let mut shapes = dot((23.6, 21.0), 3.7);
    shapes.push(Shape::Poly(vec![(20.3, 22.7), (26.9, 22.7), (23.6, 28.4)]));
    shapes
}

fn person() -> Vec<Shape> {
    let mut body = vec![(19.0, 28.2)];
    curve(&mut body, (19.0, 24.8), (21.0, 23.8), (23.6, 23.8));
    curve(&mut body, (26.2, 23.8), (28.2, 24.8), (28.2, 28.2));
    let mut shapes = dot((23.6, 20.4), 2.5);
    shapes.push(Shape::Poly(body));
    shapes
}

fn dot(at: P, r: f32) -> Vec<Shape> {
    vec![Shape::Bar(at, at, r)]
}

fn layers(kind: Kind, color: PointerColor, turn: f32, px: f32) -> Vec<Layer> {
    let (body, rim) = match color {
        PointerColor::Black => (DARK, WHITE),
        PointerColor::White => (WHITE, DARK),
    };
    let two = |shape: &dyn Fn() -> Vec<Shape>, round: f32| {
        vec![
            Layer::Ink(shape(), round + RIM, rim),
            Layer::Ink(shape(), round, body),
        ]
    };
    let wheel = |at: P, r: f32, colors: &'static [Rgb]| {
        [
            Layer::Ink(dot(at, r + 1.1), 0.0, WHITE),
            Layer::Wheel(at, r, turn, colors),
        ]
    };
    let small_arrow = || resized(arrow(), 0.72, (7.0, 4.0), SMALL_ARROW);
    // White in both sets, as on a Mac.
    let gloved = |shape: fn() -> Vec<Shape>, lines: Vec<Shape>| {
        vec![
            Layer::Ink(shape(), RIM, DARK),
            Layer::Ink(shape(), 0.0, WHITE),
            Layer::Ink(lines, 0.0, DARK),
        ]
    };
    let hand_of = |k: f32, tip: P| {
        let at = |shapes: Vec<Shape>| resized(shapes, k, HAND_TIP, tip);
        vec![
            Layer::Ink(at(hand()), RIM, DARK),
            Layer::Ink(at(hand()), 0.0, WHITE),
            Layer::Ink(at(folds(15.8, 20.0, 24.6)), 0.0, DARK),
        ]
    };
    match kind {
        Kind::Arrow => vec![
            Layer::Ink(arrow(), ROUND + THIN_RIM, rim),
            Layer::Ink(arrow(), ROUND, body),
        ],
        Kind::Hand => hand_of(1.0, HAND_TIP),
        Kind::Open => gloved(open_hand, folds(13.8, 19.5, 24.0)),
        Kind::Fist => gloved(fist, folds(13.4, 16.8, 21.0)),
        Kind::Text => vec![
            Layer::Ink(beam(px), beam_rim(px), rim),
            Layer::Ink(beam(px), 0.0, body),
        ],
        Kind::Cross => two(
            &|| {
                vec![
                    Shape::Bar((16.0, 7.0), (16.0, 25.0), 0.9),
                    Shape::Bar((7.0, 16.0), (25.0, 16.0), 0.9),
                ]
            },
            0.0,
        ),
        Kind::Up => two(&up, ROUND),
        Kind::SizeNs => two(&|| resize(&HEAD, 0.0), HEAD_ROUND),
        Kind::SizeWe => two(&|| resize(&HEAD, 90.0), HEAD_ROUND),
        Kind::SizeNwse => two(&|| resize(&HEAD, -45.0), HEAD_ROUND),
        Kind::SizeNesw => two(&|| resize(&HEAD, 45.0), HEAD_ROUND),
        Kind::Move => two(
            &|| {
                [0.0, 90.0]
                    .into_iter()
                    .flat_map(|a| resize(&MOVE_HEAD, a))
                    .collect()
            },
            HEAD_ROUND,
        ),
        Kind::Busy => wheel((16.0, 16.0), 10.0, &RAINBOW).into(),
        Kind::Working => {
            let mut l = two(&small_arrow, ROUND * 0.72);
            l.extend(wheel(BADGE, 6.6, &BALL));
            l
        }
        Kind::No => {
            let mut l = two(&small_arrow, ROUND * 0.72);
            let ((x, y), k) = (BADGE, 2.1);
            l.extend([
                Layer::Ink(dot(BADGE, 6.4), 0.0, WHITE),
                Layer::Ink(dot(BADGE, 5.7), 0.0, GREY),
                Layer::Ink(
                    vec![
                        Shape::Bar((x - k, y - k), (x + k, y + k), 0.85),
                        Shape::Bar((x - k, y + k), (x + k, y - k), 0.85),
                    ],
                    0.0,
                    DARK,
                ),
            ]);
            l
        }
        Kind::Help => two(&question_mark, 0.0),
        Kind::Pen => {
            let mut l = two(&pen, 0.0);
            l.push(Layer::Ink(
                vec![Shape::Bar(on_pen(21.4, -3.1), on_pen(21.4, 3.1), 0.5)],
                0.0,
                rim,
            ));
            l
        }
        Kind::Location => {
            let mut l = hand_of(0.8, SMALL_HAND);
            l.extend([
                Layer::Ink(pin(), 0.9, WHITE),
                Layer::Ink(pin(), 0.0, RED),
                Layer::Ink(dot((23.6, 21.0), 1.4), 0.0, WHITE),
            ]);
            l
        }
        Kind::Person => {
            let mut l = hand_of(0.8, SMALL_HAND);
            l.extend([
                Layer::Ink(person(), 0.9, WHITE),
                Layer::Ink(person(), 0.0, BLUE),
            ]);
            l
        }
    }
}

/// Colour and cover of a layer at `p`; `px` is one pixel on the grid.
fn ink(layer: &Layer, p: P, px: f32) -> (Rgb, f32) {
    let cover = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
    match layer {
        Layer::Ink(shapes, grow, rgb) => {
            let d = shapes
                .iter()
                .map(|s| distance(s, p))
                .fold(f32::MAX, f32::min);
            (*rgb, cover(d - grow))
        }
        Layer::Wheel(at, r, turn, colors) => {
            let mut sum = [0.0f32; 3];
            for i in 0..9 {
                let q = (
                    p.0 - at.0 + (i % 3 - 1) as f32 * px / 3.0,
                    p.1 - at.1 + (i / 3 - 1) as f32 * px / 3.0,
                );
                let angle = q.1.atan2(q.0) - turn + 0.8 * q.0.hypot(q.1) / r;
                let part = angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                let c = colors[(part * colors.len() as f32) as usize % colors.len()];
                for (s, v) in sum.iter_mut().zip(c) {
                    *s += v as f32 / 9.0;
                }
            }
            let d = (p.0 - at.0).hypot(p.1 - at.1) - r;
            (sum.map(|v| v.round() as u8), cover(d))
        }
    }
}

/// Straight-alpha BGRA rows from the top, `side` x `side`.
pub fn paint(kind: Kind, color: PointerColor, side: u32, turn: f32) -> Vec<u8> {
    let (hot, click) = (kind.hot(), hot_px(kind, side));
    // Shrunk around the clicking point, which sits in the middle of the pixel
    // that clicks, at every size.
    let px = 32.0 / side as f32 / FIT;
    let layers = layers(kind, color, turn, px);
    let spot = |v: u32, click: u16, hot: f32| hot + (v as f32 - click as f32) * px;
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let p = (spot(x, click.0, hot.0), spot(y, click.1, hot.1));
            let (mut rgb, mut alpha) = ([0.0f32; 3], 0.0f32);
            for layer in &layers {
                let (c, a) = ink(layer, p, px);
                for (old, new) in rgb.iter_mut().zip(c) {
                    *old = *old * (1.0 - a) + new as f32 * a;
                }
                alpha = alpha * (1.0 - a) + a;
            }
            let v = |i: usize| {
                if alpha > 0.0 {
                    (rgb[i] / alpha).round().min(255.0) as u8
                } else {
                    0
                }
            };
            out.extend([v(2), v(1), v(0), (alpha * 255.0).round() as u8]);
        }
    }
    out
}

fn hot_px(kind: Kind, side: u32) -> (u16, u16) {
    let hot = kind.hot();
    let at = |v: f32| (v * side as f32 / 32.0).round() as u16;
    (at(hot.0), at(hot.1))
}

/// Header, colours bottom-up, then the one-bit mask, as inside a .cur file.
fn dib(pixels: &[u8], side: u32) -> Vec<u8> {
    let mask_row = side.div_ceil(32) as usize * 4;
    let mut out = Vec::with_capacity(40 + pixels.len() + mask_row * side as usize);
    for v in [40, side, side * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    let row = side as usize * 4;
    for line in pixels.chunks_exact(row).rev() {
        out.extend(line);
    }
    for line in pixels.chunks_exact(row).rev() {
        let mut bits = vec![0u8; mask_row];
        for (x, p) in line.chunks_exact(4).enumerate() {
            if p[3] == 0 {
                bits[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend(bits);
    }
    out
}

fn cur_file(kind: Kind, side: u32, pixels: &[u8]) -> Vec<u8> {
    let image = dib(pixels, side);
    let (hx, hy) = hot_px(kind, side);
    // 256 is written as 0 in the one-byte sizes.
    let mut out = vec![0, 0, 2, 0, 1, 0, side as u8, side as u8, 0, 0];
    out.extend(hx.to_le_bytes());
    out.extend(hy.to_le_bytes());
    out.extend((image.len() as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(image);
    out
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend(name);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

fn ani_file(kind: Kind, color: PointerColor, side: u32) -> Vec<u8> {
    let mut head = Vec::new();
    let n = FRAMES as u32;
    for v in [36, n, n, 0, 0, 0, 0, FRAME_TICKS, 1] {
        head.extend(v.to_le_bytes());
    }
    let mut frames = b"fram".to_vec();
    for i in 0..FRAMES {
        let turn = std::f32::consts::TAU * i as f32 / FRAMES as f32;
        let picture = paint(kind, color, side, turn);
        chunk(&mut frames, b"icon", &cur_file(kind, side, &picture));
    }
    let mut body = b"ACON".to_vec();
    chunk(&mut body, b"anih", &head);
    chunk(&mut body, b"LIST", &frames);
    let mut out = Vec::new();
    chunk(&mut out, b"RIFF", &body);
    out
}

/// What `CreateIconFromResourceEx` loads: a moving pointer as an .ani file, a
/// still one as its clicking point followed by the picture.
pub fn resource(kind: Kind, color: PointerColor, side: u32) -> Vec<u8> {
    if kind.animated() {
        return ani_file(kind, color, side);
    }
    let (hx, hy) = hot_px(kind, side);
    let mut out = Vec::new();
    out.extend(hx.to_le_bytes());
    out.extend(hy.to_le_bytes());
    out.extend(dib(&paint(kind, color, side, 0.0), side));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerColor::{Black, White};

    fn at(pixels: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * side + x) * 4) as usize;
        pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn the_black_arrow_has_a_white_rim_and_the_white_one_a_black_rim() {
        let (black, white) = (
            paint(Kind::Arrow, Black, 64, 0.0),
            paint(Kind::Arrow, White, 64, 0.0),
        );
        assert_eq!(at(&black, 64, 19, 25), [12, 11, 11, 255]);
        assert_eq!(at(&white, 64, 19, 25), [255; 4]);
        // The rim is there, and only a pixel or so wide.
        let rim = |p: &[u8], light: bool| {
            (0..19)
                .map(|x| at(p, 64, x, 25))
                .filter(|c| c[3] > 100 && (c[0] > 128) == light)
                .count()
        };
        assert!((1..=2).contains(&rim(&black, true)));
        assert!((1..=2).contains(&rim(&white, false)));
        assert_eq!(at(&black, 64, 63, 0)[3], 0);
    }

    /// First and last row with something on it.
    fn rows(p: &[u8], side: u32) -> (u32, u32) {
        let full = |y: &u32| (0..side).any(|x| at(p, side, x, *y)[3] > 100);
        let top = (0..side).find(full).unwrap();
        (top, (0..side).rev().find(full).unwrap())
    }

    #[test]
    fn at_100_percent_the_arrow_is_as_tall_as_windows_own() {
        // aero_arrow.cur is 33 to 35 px tall in its 56 px picture (175 %).
        let (top, bottom) = rows(&paint(Kind::Arrow, White, 56, 0.0), 56);
        assert!((32..=37).contains(&(bottom - top + 1)), "{top} {bottom}");
    }

    #[test]
    fn the_text_pointer_has_a_solid_stem_and_a_rim_that_show_on_any_page() {
        // Over highlighted text a pointer that only flips the page got lost.
        for (color, body, rim) in [(White, 255, 11), (Black, 11, 255)] {
            for (side, wide) in [(56, 3), (61, 3), (64, 3), (96, 5)] {
                let p = paint(Kind::Text, color, side, 0.0);
                let row = hot_px(Kind::Text, side).1 as u32;
                let solid = |shade: u8| {
                    let of = |x: &u32| {
                        let c = at(&p, side, *x, row);
                        c[3] == 255 && c[1].abs_diff(shade) < 8
                    };
                    (0..side).filter(of).count()
                };
                let stem = solid(body);
                assert_eq!(stem, wide, "at {side}");
                // Whole pixels, one on each side at 175 %: two looked heavy.
                let each = if side < 96 { 1 } else { 2 };
                assert_eq!(solid(rim), 2 * each, "rim at {side}");
            }
        }
    }

    #[test]
    fn the_text_pointer_has_the_curled_ends_of_macos_not_straight_bars() {
        for side in [56u32, 61, 64, 96, 128] {
            let p = paint(Kind::Text, White, side, 0.0);
            let (top, bottom) = rows(&p, side);
            let stem = hot_px(Kind::Text, side).0 as u32;
            let on = |x: u32, y: u32| at(&p, side, x, y)[3] > 100;
            // The tips reach highest; the stem starts lower, between them.
            assert!(!on(stem, top), "{side}");
            assert!((0..stem).any(|x| on(x, top)), "{side}");
            assert!((stem + 1..side).any(|x| on(x, top)), "{side}");
            for y in top..=bottom {
                for x in 1..=stem.min(side - 1 - stem) {
                    let c = at(&p, side, stem + x, y);
                    assert!(c[3].abs_diff(at(&p, side, stem - x, y)[3]) < 3);
                    assert!(c[3].abs_diff(at(&p, side, stem + x, top + bottom - y)[3]) < 3);
                }
            }
        }
    }

    #[test]
    fn the_arrow_has_round_corners() {
        // Rows from the first of the body: a sharp tip starts one pixel wide.
        let side = 128;
        let p = paint(Kind::Arrow, White, side, 0.0);
        let light = |y: u32| (0..side).filter(|x| at(&p, side, *x, y)[0] > 200).count();
        let first = (0..side).find(|y| light(*y) > 0).unwrap();
        assert!(light(first) >= 3, "{}", light(first));
    }

    #[test]
    fn the_four_heads_of_the_move_pointer_stand_apart() {
        for color in [Black, White] {
            let p = paint(Kind::Move, color, 64, 0.0);
            // Nothing between two neighbouring heads, on each diagonal.
            for (x, y) in [(24, 24), (40, 24), (24, 40), (40, 40)] {
                assert_eq!(at(&p, 64, x, y)[3], 0, "{x} {y}");
            }
        }
    }

    #[test]
    fn every_hand_has_three_lines_and_the_closed_one_is_the_smallest() {
        // Dark runs with white on both sides, on a row through the lines.
        let lines = |kind: Kind, y: f32| {
            let p = paint(kind, White, 128, 0.0);
            let hot = (kind.hot().1, hot_px(kind, 128).1 as f32);
            let row = (hot.1 + (y - hot.0) * 4.0 * FIT) as u32;
            let dark: Vec<bool> = (0..128)
                .map(|x| at(&p, 128, x, row))
                .filter(|c| c[3] == 255)
                .map(|c| c[0] < 128)
                .collect();
            // Less the two sides of the rim.
            dark.chunk_by(|a, b| a == b).filter(|r| r[0]).count() - 2
        };
        assert_eq!(lines(Kind::Hand, 23.0), 3);
        assert_eq!(lines(Kind::Open, 22.0), 3);
        assert_eq!(lines(Kind::Fist, 19.0), 3);
        let tall = |kind| {
            let (top, bottom) = rows(&paint(kind, White, 128, 0.0), 128);
            bottom - top
        };
        assert!(tall(Kind::Fist) + 20 < tall(Kind::Open));
    }

    #[test]
    fn no_pointer_is_cut_at_the_edge_and_each_clicks_where_it_shows() {
        for side in (16..=64).chain([84, 96, 112, 127]) {
            for kind in Kind::ALL.into_iter().chain(Kind::OWN) {
                let p = paint(kind, Black, side, 0.0);
                for i in 0..side {
                    for (x, y) in [(i, 0), (i, side - 1), (0, i), (side - 1, i)] {
                        assert!(at(&p, side, x, y)[3] == 0, "{kind:?} at {side}");
                    }
                }
                let (hx, hy) = hot_px(kind, side);
                assert!(
                    at(&p, side, hx as u32, hy as u32)[3] > 0,
                    "{kind:?} at {side}"
                );
            }
        }
    }

    #[test]
    fn diagonal_resize_pointers_lean_the_way_the_window_corner_does() {
        let nwse = paint(Kind::SizeNwse, Black, 64, 0.0);
        let nesw = paint(Kind::SizeNesw, Black, 64, 0.0);
        assert!(at(&nwse, 64, 20, 20)[3] > 0 && at(&nwse, 64, 44, 20)[3] == 0);
        assert!(at(&nesw, 64, 44, 20)[3] > 0 && at(&nesw, 64, 20, 20)[3] == 0);
    }

    #[test]
    fn all_seventeen_windows_pointers_have_their_own_picture() {
        let mut ids: Vec<u32> = Kind::ALL.iter().map(|k| k.system_id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 17);
        for color in [Black, White] {
            for (i, a) in Kind::ALL.iter().enumerate() {
                for b in &Kind::ALL[i + 1..] {
                    assert_ne!(paint(*a, color, 32, 0.0), paint(*b, color, 32, 0.0));
                }
            }
        }
    }

    #[test]
    fn the_waiting_wheel_turns_and_both_colours_share_it() {
        assert_ne!(
            paint(Kind::Busy, Black, 32, 0.0),
            paint(Kind::Busy, Black, 32, 0.5)
        );
        assert_eq!(
            paint(Kind::Busy, Black, 32, 0.0),
            paint(Kind::Busy, White, 32, 0.0)
        );
    }

    #[test]
    fn packed_pointers_have_the_sizes_their_headers_promise() {
        let still = resource(Kind::Hand, Black, 56);
        assert_eq!(still.len(), 4 + 40 + 56 * 56 * 4 + 56 * 8);
        assert_eq!(&still[..4], [23, 0, 7, 0]);
        let ani = resource(Kind::Busy, Black, 32);
        assert_eq!(&ani[..4], b"RIFF");
        let len = u32::from_le_bytes(ani[4..8].try_into().unwrap()) as usize;
        assert_eq!(len + 8, ani.len());
        assert_eq!(ani.windows(4).filter(|w| w == b"icon").count(), FRAMES);
    }

    #[test]
    fn the_whole_set_stays_small() {
        let total: usize = Kind::ALL
            .iter()
            .map(|k| resource(*k, Black, side_at_175()).len())
            .sum();
        assert!(total < 1_000_000, "{total}");
    }

    fn side_at_175() -> u32 {
        crate::pointer::side(32, 168, 100)
    }
}
