//! Draws the same scenes with the GPU and with Rune's CPU painter, and compares the pictures.
//!
//! `RUNE_GLES2_SHOTS=<folder>` writes both as PPM files.

use rune_cpu_boot::{PresentFrame, Scene, Target, attach_text};
use rune_gles2::{Renderer, egl::Context};
use rune_image::pixels::ImageAtlas;
use rune_paint::{ClipCurve, Instance, Kind, LayerSpec, NO_CLIP, SpatialNode, pack_fade};
use rune_text::Atlas;

const W: u32 = 320;
const H: u32 = 200;

/// ANGLE crashes when several threads draw at once.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Pictures {
    gpu: Vec<u8>,
    cpu: Vec<u8>,
    renderer: Renderer,
}

fn base(kind: Kind, rect: [f32; 4]) -> Instance {
    let mut i: Instance = bytemuck::Zeroable::zeroed();
    (i.rect, i.clip) = (rect, NO_CLIP);
    i.params = [0.0, kind.as_f32(), 0.0, 1.0];
    i
}

fn color(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r * a, g * a, b * a, a]
}

fn boxed(rect: [f32; 4], radius: f32, fill: [f32; 4]) -> Instance {
    Instance {
        radii: [radius; 4],
        fill,
        ..base(Kind::Rect, rect)
    }
}

fn draw(list: &[Instance], nodes: &[SpatialNode]) -> Option<Pictures> {
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Err(why) = rune_gles2::egl::available() {
        eprintln!("skipped: {why}");
        return None;
    }
    let context = Context::offscreen((W, H)).expect("a context");
    let mut renderer = Renderer::new(&context.gl);
    let mut atlas = Atlas::new();
    attach_text(&mut atlas);
    let images = ImageAtlas::default();
    let clear = [0.1, 0.12, 0.2, 1.0];
    let scene = Scene::new(list, &atlas, &images, (W, H), clear)
        .lcd(false)
        .spatial_nodes(nodes);
    let mut cpu = vec![0; (W * H * 4) as usize];
    rune_cpu_boot::paint(&scene, &mut Target::new(&mut cpu, W, H), 1)
        .unwrap_or_else(|e| panic!("cpu: {}", e.name()));
    for px in cpu.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let frame = PresentFrame {
        scene: &scene,
        instances: list,
        spatial_nodes: nodes,
        atlas: &atlas,
        images: &images,
        size: (W, H),
        clear,
        fade_stops: [0.0; 2],
        srgb_blend: true,
    };
    let drawn = renderer.draw(&context.gl, &frame).expect("no GL failure");
    assert_eq!(drawn, Ok(true));
    let rows = context.gl.read_pixels(0, 0, W as i32, H as i32);
    let gpu = rows
        .as_chunks::<{ W as usize * 4 }>()
        .0
        .iter()
        .rev()
        .flatten()
        .copied()
        .collect();
    assert_eq!(context.gl.get_error(), 0);
    assert_eq!(
        renderer.draw(&context.gl, &frame),
        Ok(Ok(false)),
        "the same frame again"
    );
    Some(Pictures { gpu, cpu, renderer })
}

/// Fails if any channel is off by more than `most`, or more than `share` of the pixels by over 2.
fn same(
    name: &str,
    list: &[Instance],
    nodes: &[SpatialNode],
    most: u8,
    share: f32,
) -> Option<Renderer> {
    let p = draw(list, nodes)?;
    if let Some(folder) = std::env::var_os("RUNE_GLES2_SHOTS") {
        for (kind, px) in [("gpu", &p.gpu), ("cpu", &p.cpu)] {
            let mut out = format!("P6 {W} {H} 255\n").into_bytes();
            out.extend(
                px.as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|c| [c[0], c[1], c[2]]),
            );
            std::fs::write(
                std::path::Path::new(&folder).join(format!("{name}-{kind}.ppm")),
                out,
            )
            .expect("write");
        }
    }
    let off = |n: usize| {
        (0..4)
            .map(|c| p.gpu[n * 4 + c].abs_diff(p.cpu[n * 4 + c]))
            .max()
            .unwrap_or(0)
    };
    let count = (W * H) as usize;
    let worst = (0..count).max_by_key(|n| off(*n)).expect("pixels");
    let many = (0..count).filter(|n| off(*n) > 2).count() as f32 / count as f32;
    let at = (worst as u32 % W, worst as u32 / W);
    let texel = |px: &[u8]| px[worst * 4..worst * 4 + 4].to_vec();
    eprintln!(
        "{name}: worst {} at {at:?}, {:.3}% off by more than 2, {} calls",
        off(worst),
        many * 100.0,
        p.renderer.calls
    );
    assert!(
        off(worst) <= most && many <= share,
        "{name}: gpu {:?} cpu {:?} at {at:?}, {many} of the pixels differ",
        texel(&p.gpu),
        texel(&p.cpu)
    );
    Some(p.renderer)
}

const RED: [f32; 4] = [0.8, 0.2, 0.1, 1.0];

#[test]
fn boxes() {
    let list = [
        boxed([10.0, 10.0, 60.0, 40.0], 0.0, RED),
        boxed([80.25, 10.5, 60.5, 40.0], 0.0, color(0.2, 0.9, 0.4, 0.5)),
        boxed([150.0, 10.0, 60.0, 40.0], 12.0, RED),
        boxed([220.0, 10.0, 80.0, 40.0], 20.0, color(1.0, 1.0, 1.0, 0.7)),
        Instance {
            radii: [0.0, 6.0, 12.0, 20.0],
            ..boxed([10.0, 70.0, 80.0, 50.0], 0.0, RED)
        },
        boxed([110.3, 70.6, 80.0, 50.0], -14.0, RED),
        boxed([210.0, 70.0, 50.0, 50.0], -40.0, RED),
        boxed([10.0, 130.0, 30.0, 60.0], 90.0, RED),
        boxed([60.0, 150.0, 200.0, 1.0], 0.0, color(1.0, 1.0, 1.0, 0.4)),
    ];
    same("boxes", &list, &[], 3, 0.001);
}

#[test]
fn borders() {
    let ring = |rect, radius, width: f32, fill, border: [f32; 4]| {
        let mut i = Instance {
            border,
            ..boxed(rect, radius, fill)
        };
        i.params[0] = width;
        i
    };
    let white = [1.0; 4];
    let mut sides = ring([200.0, 120.0, 90.0, 50.0], 0.0, 4.0, RED, white);
    sides.uv = [1.0, 2.0, 3.0, 4.0];
    let list = [
        ring([10.0, 10.0, 60.0, 40.0], 0.0, 2.0, RED, white),
        ring([90.0, 10.0, 60.0, 40.0], 10.0, 3.0, RED, white),
        ring([170.0, 10.0, 60.0, 40.0], 10.0, 1.5, [0.0; 4], white),
        ring([10.0, 70.0, 100.0, 60.0], -16.0, 4.0, RED, white),
        ring(
            [130.0, 60.0, 50.0, 50.0],
            25.0,
            6.0,
            RED,
            color(1.0, 1.0, 1.0, 0.5),
        ),
        ring([20.0, 145.0, 60.0, 40.0], 3.0, 8.0, RED, white),
        sides,
    ];
    same("borders", &list, &[], 6, 0.002);
}

#[test]
fn gradients_and_shadows() {
    let shadow = |rect, radius, sigma, fill| {
        let mut i = Instance {
            radii: [radius; 4],
            fill,
            ..base(Kind::Shadow, rect)
        };
        i.params[2] = sigma;
        i
    };
    let list = [
        shadow(
            [30.0, 30.0, 200.0, 100.0],
            12.0,
            6.0,
            color(0.0, 0.0, 0.0, 0.6),
        ),
        Instance {
            uv: color(0.1, 0.2, 0.9, 1.0),
            radii: [12.0; 4],
            fill: RED,
            ..base(Kind::Gradient, [30.0, 25.0, 200.0, 100.0])
        },
        shadow(
            [250.4, 40.3, 30.0, 20.0],
            4.0,
            3.0,
            color(1.0, 0.8, 0.0, 1.0),
        ),
    ];
    same("shadows", &list, &[], 3, 0.002);
}

#[test]
fn clips() {
    let clipped = |mut i: Instance, clip: [f32; 4], radius: f32, curve| {
        i.clip = clip;
        if radius > 0.0 {
            i.round_clip(radius, curve);
        }
        i
    };
    let mut faded = boxed([170.0, 90.0, 120.0, 90.0], 10.0, RED);
    faded.clip = [170.0, 90.0, 290.0, 180.0];
    faded.fade = pack_fade([20.0, 0.0, -30.0, 16.0], faded.clip, faded.clip);
    let list = [
        clipped(
            boxed([10.0, 10.0, 100.0, 60.0], 0.0, RED),
            [20.0, 5.0, 90.0, 50.0],
            0.0,
            ClipCurve::Circular,
        ),
        clipped(
            boxed([120.0, 10.0, 100.0, 60.0], 0.0, RED),
            [130.0, 15.0, 210.0, 65.0],
            14.0,
            ClipCurve::Circular,
        ),
        clipped(
            boxed([230.0, 10.0, 80.0, 60.0], 8.0, RED),
            [235.0, 5.0, 305.0, 60.0],
            20.0,
            ClipCurve::Continuous,
        ),
        clipped(
            boxed([10.0, 90.0, 100.0, 60.0], 0.0, RED),
            [20.5, 95.25, 90.75, 140.5],
            0.0,
            ClipCurve::Circular,
        ),
        faded,
    ];
    same("clips", &list, &[], 6, 0.004);
}

#[test]
fn scrolled() {
    let nodes = [
        SpatialNode::IDENTITY,
        SpatialNode {
            offset: [-37.0, 5.0],
            clip: [20.0, 0.0, 200.0, 200.0],
            ..SpatialNode::IDENTITY
        },
        SpatialNode {
            offset: [10.0, 100.0],
            opacity: 0.5,
            ..SpatialNode::IDENTITY
        },
    ];
    let list = [
        boxed([30.0, 10.0, 60.0, 40.0], 8.0, RED).with_spatial_id(1),
        boxed([200.0, 10.0, 60.0, 40.0], 8.0, RED).with_spatial_id(1),
        boxed([30.0, 10.0, 60.0, 40.0], 8.0, RED).with_spatial_id(2),
    ];
    same("scrolled", &list, &nodes, 3, 0.001);
}

#[test]
fn layers() {
    let layer = |bounds, opacity, radius: f32| {
        Instance::begin_layer(
            bounds,
            NO_CLIP,
            LayerSpec {
                opacity,
                clip_radius: radius,
                ..LayerSpec::default()
            },
        )
    };
    let mut round = layer([120.0, 10.0, 80.0, 60.0], 0.8, 0.0);
    round.clip = [120.0, 10.0, 200.0, 70.0];
    round.round_clip(16.0, ClipCurve::Circular);
    let list = [
        layer([10.0, 10.0, 90.0, 60.0], 0.5, 0.0),
        boxed([10.0, 10.0, 60.0, 40.0], 8.0, RED),
        boxed([40.0, 30.0, 60.0, 40.0], 8.0, [1.0; 4]),
        Instance::end_layer(),
        round,
        boxed([120.0, 10.0, 80.0, 60.0], 0.0, RED),
        layer([130.0, 20.0, 60.0, 40.0], 0.4, 0.0),
        boxed([130.0, 20.0, 40.0, 30.0], 0.0, [1.0; 4]),
        boxed([150.0, 30.0, 40.0, 30.0], 0.0, [0.0, 0.0, 0.0, 1.0]),
        Instance::end_layer(),
        Instance::end_layer(),
        layer([10.0, 100.0, 200.0, 40.0], 0.3, 0.0),
        boxed([10.0, 100.0, 50.0, 40.0], 8.0, RED),
        boxed([90.0, 100.0, 50.0, 40.0], 8.0, [1.0; 4]),
        Instance::end_layer(),
    ];
    same("layers", &list, &[], 4, 0.002);
}

#[test]
fn painted_shapes() {
    let mut line = Instance {
        radii: [20.0, 20.0, 100.0, 60.0],
        fill: [1.0; 4],
        ..base(Kind::Segment, [15.0, 15.0, 90.0, 50.0])
    };
    line.params = [3.0, Kind::Segment.as_f32(), 1.0, 1.0];
    let mut inset = Instance {
        radii: [10.0; 4],
        fill: color(0.0, 0.0, 0.0, 0.8),
        ..base(Kind::Inset, [150.0, 20.0, 80.0, 60.0])
    };
    inset.params = [2.0, Kind::Inset.as_f32(), 5.0, 1.0];
    let mut radial = Instance {
        fill: RED,
        border: [1.0; 4],
        uv: [40.0, 30.0, 40.0, 30.0],
        ..base(Kind::Radial, [20.0, 100.0, 80.0, 60.0])
    };
    radial.params = [0.0, Kind::Radial.as_f32(), 0.0, 1.0];
    let list = [
        boxed([140.0, 10.0, 100.0, 80.0], 0.0, [1.0; 4]),
        line,
        inset,
        radial,
    ];
    if let Some(r) = same("painted", &list, &[], 3, 0.001) {
        assert_eq!(r.painted, 0, "the second frame reuses the pictures");
    }
}

#[test]
fn a_row_of_cards_takes_few_calls() {
    let list: Vec<Instance> = (0..6)
        .flat_map(|n| {
            let x = 10.0 + n as f32 * 50.0;
            [
                boxed([x, 10.0, 40.0, 60.0], 8.0, RED),
                boxed([x + 5.0, 15.0, 30.0, 20.0], 4.0, [1.0; 4]),
            ]
        })
        .collect();
    if let Some(r) = same("cards", &list, &[], 3, 0.001) {
        assert!(r.calls <= 4, "{} calls", r.calls);
    }
}
