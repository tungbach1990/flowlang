struct Body {
    x: f64,
    y: f64,
    z: f64,
    vx: f64,
    vy: f64,
    vz: f64,
    mass: f64,
}

fn step(bodies: &mut [Body], dt: f64) {
    let n = bodies.len();
    for i in 0..n {
        let ix = bodies[i].x;
        let iy = bodies[i].y;
        let iz = bodies[i].z;
        let im = bodies[i].mass;
        let mut dvx = 0.0f64;
        let mut dvy = 0.0f64;
        let mut dvz = 0.0f64;
        for j in (i + 1)..n {
            let dx = ix - bodies[j].x;
            let dy = iy - bodies[j].y;
            let dz = iz - bodies[j].z;
            let d2 = dx * dx + dy * dy + dz * dz + 0.01;
            let mag = dt / (d2 * d2);
            let jm = bodies[j].mass * mag;
            dvx -= dx * jm;
            dvy -= dy * jm;
            dvz -= dz * jm;
            let im_mag = im * mag;
            bodies[j].vx += dx * im_mag;
            bodies[j].vy += dy * im_mag;
            bodies[j].vz += dz * im_mag;
        }
        bodies[i].vx += dvx;
        bodies[i].vy += dvy;
        bodies[i].vz += dvz;
    }
    for body in bodies.iter_mut() {
        body.x += body.vx * dt;
        body.y += body.vy * dt;
        body.z += body.vz * dt;
    }
}

fn main() {
    let n: i64 = 600;
    let mut bodies: Vec<Body> = Vec::with_capacity(n as usize);
    for i in 0..n {
        bodies.push(Body {
            x: ((i * 37 + 11) % 100 - 50) as f64 * 0.1,
            y: ((i * 53 + 19) % 100 - 50) as f64 * 0.1,
            z: ((i * 71 + 23) % 100 - 50) as f64 * 0.1,
            vx: ((i * 13 + 5) % 21 - 10) as f64 * 0.01,
            vy: ((i * 17 + 7) % 21 - 10) as f64 * 0.01,
            vz: ((i * 29 + 3) % 21 - 10) as f64 * 0.01,
            mass: ((i % 7) + 1) as f64 * 0.1,
        });
    }

    for _ in 0..600 {
        step(&mut bodies, 0.001);
    }

    let mut checksum = 0.0f64;
    for b in &bodies {
        checksum += b.x + b.y + b.z + b.vx + b.vy + b.vz;
    }
    println!("{}", (checksum * 10000.0).round() as i64);
}
