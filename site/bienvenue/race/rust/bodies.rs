use crate::race_at;

// The sun and four planets pull on one another.
// split_at_mut says that a is none of the others, and the compiler takes two square roots at a time. With all[i] and all[j], as in C, this takes as long as C.

struct Body { x: f64, y: f64, z: f64, u: f64, v: f64, w: f64, mass: f64 }

fn step(all: &mut [Body; 5], dt: f64) {
    for i in 0..5 {
        let (before, after) = all.split_at_mut(i + 1);
        let a = &mut before[i];
        for b in after {
            let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
            let far = x * x + y * y + z * z;
            let pull = dt / (far * far.sqrt());
            a.u -= x * b.mass * pull; a.v -= y * b.mass * pull; a.w -= z * b.mass * pull;
            b.u += x * a.mass * pull; b.v += y * a.mass * pull; b.w += z * a.mass * pull;
        }
    }
    for a in all {
        a.x += dt * a.u; a.y += dt * a.v; a.z += dt * a.w;
    }
}

fn energy(all: &[Body; 5]) -> f64 {
    let mut sum = 0.0;
    for (i, a) in all.iter().enumerate() {
        sum += 0.5 * a.mass * (a.u * a.u + a.v * a.v + a.w * a.w);
        for b in &all[i + 1..] {
            let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
            sum -= a.mass * b.mass / (x * x + y * y + z * z).sqrt();
        }
    }
    sum
}

pub fn work(steps: i64) -> f64 {
    let mut all = [
        Body { x: 0.0, y: 0.0, z: 0.0, u: 0.0, v: 0.0, w: 0.0, mass: 40.0 },
        Body { x: 5.0, y: -1.0, z: 0.0, u: 0.5, v: 2.75, w: 0.0, mass: 0.04 },
        Body { x: 8.0, y: 4.0, z: 0.5, u: -1.0, v: 1.75, w: 0.0, mass: 0.01 },
        Body { x: 12.0, y: -15.0, z: 0.25, u: 1.0, v: 0.75, w: 0.0, mass: 0.002 },
        Body { x: 15.0, y: -25.0, z: 0.125, u: 1.0, v: 0.5, w: 0.0, mass: 0.002 },
    ];
    for i in 0..steps {
        step(&mut all, 0.01);
        if i % 4096 == 0 { race_at(i); }
    }
    energy(&all)
}
