//! What stays in the wall: the two tracks up the jambs and back under the
//! ceiling, what holds them, and the torsion bar with its springs (DEC-493).

use super::{Layout, Piece, Slot};
use crate::defaults::doors::*;
use crate::door_zone::sine::{SCALE, sine_cosine};
use crate::length::Length;
use crate::opening_model::shapes::{along_x, rod, snap};

/// The bend is drawn as this many straight pieces of this many degrees.
const STEPS: u32 = 6;
const STEP_DEGREES: u32 = 90 / STEPS;

fn nm(l: Length) -> i64 {
    l.nanometers()
}

/// An inch, in nanometers.
const IN: i64 = 25_400_000;

/// `n`/`d` inches, in nanometers.
fn inches(n: i64, d: i64) -> i64 {
    IN * n / d
}

/// The point of the track `o` outward of its middle line after `step` pieces
/// of the bend, as (back, z).
fn on_bend(layout: &Layout, o: i64, step: u32) -> [i64; 2] {
    let (sin, cos) = sine_cosine(step * STEP_DEGREES);
    let r = layout.radius + o;
    let part = |unit: i128| {
        let v = i64::try_from(i128::from(r) * unit / SCALE).unwrap_or(r);
        // The ends meet the straight pieces exactly.
        if step == 0 || step == STEPS {
            v
        } else {
            snap(v)
        }
    };
    [layout.radius - part(cos), layout.bend + part(sin)]
}

/// The cross sections, as (back, z) quads, of the strip of track between
/// `from` and `to` outward of its middle line, from the floor to the end.
fn strip(layout: &Layout, from: i64, to: i64) -> Vec<[[i64; 2]; 4]> {
    let (bend, radius, end) = (layout.bend, layout.radius, layout.end());
    let level = bend + radius;
    let mut out = vec![[[-to, 0], [-from, 0], [-from, bend], [-to, bend]]];
    out.extend((0..STEPS).map(|k| {
        [
            on_bend(layout, from, k),
            on_bend(layout, to, k),
            on_bend(layout, to, k + 1),
            on_bend(layout, from, k + 1),
        ]
    }));
    out.push([
        [radius, level + from],
        [end, level + from],
        [end, level + to],
        [radius, level + to],
    ]);
    out
}

/// Both tracks: a channel open toward the door, a web and two lips.
fn tracks(layout: &Layout, out: &mut Vec<Piece>) {
    let half = layout.depth / 2;
    let gauge = nm(GARAGE_TRACK_GAUGE);
    let outer = layout.pb + nm(GARAGE_TRACK_WIDTH);
    let web = [outer - gauge, outer];
    let lip = [web[0] - nm(GARAGE_TRACK_LIP), web[0]];
    for (x, from, to) in [
        (web, -half, half),
        (lip, half - gauge, half),
        (lip, -half, gauge - half),
    ] {
        for quad in strip(layout, from, to) {
            let ring = quad.map(|[back, z]| [layout.y(back), z]);
            for x in [x, layout.mirrored(x)] {
                out.push(Piece::fixed(Slot::Track, along_x(&ring, x)));
            }
        }
    }
}

/// The straps from the wall to each upright track, and from the ceiling down
/// to the far end of each level one.
fn supports(layout: &Layout, out: &mut Vec<Piece>) {
    let outer = layout.pb + nm(GARAGE_TRACK_WIDTH);
    let gauge = nm(GARAGE_TRACK_GAUGE);
    let mut add = |x: [i64; 2], back: [i64; 2], z: [i64; 2]| {
        for x in [x, layout.mirrored(x)] {
            out.push(Piece::fixed(Slot::Track, layout.block(x, back, z)));
        }
    };
    if layout.on_face && layout.height >= inches(16, 1) {
        let wall = -layout.half();
        for z in [
            inches(6, 1),
            layout.height / 2,
            layout.height - inches(6, 1),
        ] {
            add([outer, outer + IN], [wall, wall + gauge], [z - IN, z + IN]);
        }
    }
    let top = layout.bend + layout.radius + layout.depth / 2;
    if let Some(ceiling) = layout.ceiling.filter(|c| *c > top) {
        let end = layout.end();
        add(
            [outer - gauge, outer],
            [end - IN, end - IN / 4],
            [top, ceiling],
        );
    }
}

/// In the reveal the tracks stand where the panels do not reach, so a stop
/// behind the panels' edges keeps the daylight out. It reaches the head: what
/// is above the ceiling is inside the wall. On the face the panels lap the
/// opening.
fn stops(layout: &Layout, out: &mut Vec<Piece>) {
    if layout.on_face {
        return;
    }
    let back = [-layout.half() - IN / 4, -layout.half()];
    let x = [layout.x0, layout.pa + IN];
    for x in [x, layout.mirrored(x)] {
        out.push(Piece::fixed(
            Slot::Hardware,
            layout.block(x, back, [0, layout.height]),
        ));
    }
}

/// The shaft over the door with a drum at each end, two springs beside the
/// middle and what holds them: on the wall over the head where the track
/// bends high enough above it, and behind the open door where it does not.
fn torsion(layout: &Layout, out: &mut Vec<Piece>) {
    let level = layout.bend + layout.radius;
    let front =
        layout.on_face && layout.bend == layout.height && layout.radius >= nm(GARAGE_BAR_RADIUS);
    let (back, z) = if front {
        (nm(GARAGE_BAR_BACK), level - IN / 4)
    } else {
        (layout.end(), level)
    };
    let outer = layout.pb + nm(GARAGE_TRACK_WIDTH);
    // Over the head the drums stand outside the tracks, behind the door
    // between them.
    let drum = if front {
        [outer + IN / 4, outer + inches(5, 4)]
    } else {
        [layout.pb + IN / 4, layout.pb + inches(5, 4)]
    };
    let y = layout.y(back);
    let shaft = [layout.mirror(drum[1]), drum[1]];
    out.push(Piece::fixed(
        Slot::Track,
        rod(shaft, y, z, nm(GARAGE_SHAFT_RADIUS)),
    ));
    for x in [drum, layout.mirrored(drum)] {
        out.push(Piece::fixed(
            Slot::Track,
            rod(x, y, z, nm(GARAGE_DRUM_RADIUS)),
        ));
    }
    let middle = layout.x0 + (layout.x1 - layout.x0) / 2;
    let start = middle + inches(3, 1);
    let long = snap((layout.x1 - layout.x0) / 5).min(layout.pb - inches(4, 1) - start);
    if long >= IN {
        let spring = [start, start + long];
        for x in [spring, layout.mirrored(spring)] {
            out.push(Piece::fixed(
                Slot::Hardware,
                rod(x, y, z, nm(GARAGE_SPRING_RADIUS)),
            ));
        }
    }
    let brackets = [z - inches(2, 1), z + inches(5, 4)];
    if front {
        let wall = -layout.half();
        let plate = [outer + inches(5, 4), outer + inches(3, 2)];
        for x in [plate, layout.mirrored(plate)] {
            out.push(Piece::fixed(
                Slot::Track,
                layout.block(x, [wall, back + IN], brackets),
            ));
        }
        out.push(Piece::fixed(
            Slot::Track,
            layout.block([middle - IN, middle + IN], [wall, back + IN / 2], brackets),
        ));
    } else if let Some(ceiling) = layout.ceiling.filter(|c| *c > level) {
        out.push(Piece::fixed(
            Slot::Track,
            layout.block(
                [middle - IN, middle + IN],
                [back - IN / 4, back + IN / 4],
                [level, ceiling],
            ),
        ));
    }
}

pub(super) fn pieces(layout: &Layout, out: &mut Vec<Piece>) {
    tracks(layout, out);
    supports(layout, out);
    stops(layout, out);
    torsion(layout, out);
}
