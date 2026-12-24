use super::*;

fn cube() -> Mesh {
    Mesh::cube(Vec3::new(1.0, 1.0, 1.0))
}

/// Every edge is used once in each direction: watertight and consistently wound.
fn closed(m: &Mesh) -> bool {
    let mut edges = HashMap::new();
    for f in &m.faces {
        for (i, &a) in f.iter().enumerate() {
            *edges.entry((a, f[(i + 1) % f.len()])).or_insert(0) += 1;
        }
    }
    edges.iter().all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
}

fn volume(m: &Mesh) -> f32 {
    let data = m.to_mesh_data(false);
    let at = |i: u32| {
        let p = data.vertices[i as usize].position;
        Vec3::new(p[0], p[1], p[2])
    };
    data.indices.chunks(3).map(|t| at(t[0]).dot(cross(at(t[1]), at(t[2]))) / 6.0).sum()
}

#[test]
fn cube_is_closed_and_outward() {
    let m = cube();
    assert!(closed(&m));
    assert!((volume(&m) - 8.0).abs() < 1e-4);
}

#[test]
fn extrude_and_inset() {
    let mut m = cube();
    m.extrude(2, 1.0).unwrap();
    assert!(closed(&m));
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 10));
    assert!((volume(&m) - 12.0).abs() < 1e-4);
    m.inset(2, 0.25).unwrap();
    assert!(closed(&m));
    let corner = m.vertices[m.faces[2][0] as usize];
    assert!((corner.x.abs() - 0.75).abs() < 1e-5 && (corner.z.abs() - 0.75).abs() < 1e-5);
    assert!((volume(&m) - 12.0).abs() < 1e-4);
    assert!(m.inset(2, 5.0).is_err());
    assert!(m.extrude(99, 1.0).is_err());
}

#[test]
fn catmull_clark_cube() {
    let m = cube().catmull_clark();
    assert_eq!((m.vertices.len(), m.faces.len()), (26, 24));
    assert!(closed(&m));
    // A cube corner moves to 5/9 of its distance from the centre.
    assert!((m.vertices[0].x + 5.0 / 9.0).abs() < 1e-5);
    let v = volume(&cube().subdivide(3));
    assert!(v > 2.0 && v < 5.0);
}

#[test]
fn open_border_stays_in_its_plane() {
    let mut plane = cube();
    plane.faces = vec![vec![4, 5, 6, 7]];
    let m = plane.subdivide(2);
    assert_eq!(m.faces.len(), 16);
    assert!(m.faces.iter().flatten().all(|&i| m.vertices[i as usize].z == 1.0));
}

#[test]
fn mirror_welds_the_seam() {
    let mut half = cube();
    for v in &mut half.vertices {
        v.x = (v.x + 1.0) * 0.5;
    }
    let m = half.mirror(Axis::X);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 10));
    assert!(closed(&m));
    assert!((volume(&m) - 8.0).abs() < 1e-4);
}

#[test]
fn array_and_modifier_stack() {
    let stack = [Modifier::Array { count: 3, offset: Vec3::new(3.0, 0.0, 0.0) }];
    let m = cube().with_modifiers(&stack);
    assert_eq!((m.vertices.len(), m.faces.len()), (24, 18));
    assert!(closed(&m));
    assert!((volume(&m) - 24.0).abs() < 1e-3);
}

#[test]
fn obj_round_trip_and_errors() {
    let m = cube();
    assert_eq!(Mesh::from_obj(&m.to_obj()).unwrap(), m);
    let t = Mesh::from_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3/1/1 -2//2 -1\n").unwrap();
    assert_eq!(t.faces, vec![vec![0, 1, 2]]);
    assert!(Mesh::from_obj("v 0 0 0\nf 1 2 3").unwrap_err().starts_with("line 2"));
}

#[test]
fn concave_face_keeps_its_area() {
    let m = Mesh::from_obj("v 0 0 0\nv 2 0 0\nv 2 1 0\nv 1 1 0\nv 1 2 0\nv 0 2 0\nf 1 2 3 4 5 6\n").unwrap();
    let data = m.to_mesh_data(false);
    let at = |i: u32| {
        let p = data.vertices[i as usize].position;
        Vec3::new(p[0], p[1], p[2])
    };
    let area: f32 = data.indices.chunks(3).map(|t| cross(at(t[1]) - at(t[0]), at(t[2]) - at(t[0])).z * 0.5).sum();
    assert_eq!(data.indices.len(), 12);
    assert!((area - 3.0).abs() < 1e-5);
}

#[test]
fn smooth_data_shares_vertices() {
    assert_eq!(cube().to_mesh_data(true).vertices.len(), 8);
    assert_eq!(cube().to_mesh_data(false).vertices.len(), 24);
}
