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
fn catmull_clark_creases_keep_a_corner_sharp() {
    let m = cube();
    let creases = [(0, 1, 1.0), (0, 3, 1.0), (0, 4, 1.0)];
    let sharp = m.subdivide_with_creases(&creases);
    assert_eq!((sharp.vertices.len(), sharp.faces.len()), (26, 24));
    assert_eq!(sharp.vertices[0], m.vertices[0]);

    let soft = m.subdivide_with_creases(&[(0, 1, 0.0)]);
    assert_eq!(soft, m.catmull_clark());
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

#[test]
fn selection_modes_and_picking() {
    let m = cube();
    assert_eq!(m.edges().len(), 12);
    let face = m.select_faces(&[4]);
    assert_eq!((face.vertices.len(), face.edges.len()), (4, 4));
    assert_eq!(m.select_vertices(&[4, 5, 6, 7]).faces, face.faces);
    let edges: Vec<Edge> = face.edges.iter().copied().collect();
    assert_eq!(m.select_edges(&edges), face);
    assert_eq!(m.grow(&face).faces.len(), 5);
    let hit = m.pick(Vec3::new(0.9, 0.7, 5.0), Vec3::new(0.0, 0.0, -1.0)).unwrap();
    assert_eq!((hit.face, hit.vertex, hit.edge), (4, 6, Edge::new(5, 6)));
    assert!((hit.distance - 4.0).abs() < 1e-5);
    assert!(m.pick(Vec3::new(3.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0)).is_none());
}

#[test]
fn loop_cut_ring_and_edge_loop() {
    let mut m = cube();
    let cut = m.loop_cut(Edge::new(0, 1), 0.25).unwrap();
    assert_eq!((m.vertices.len(), m.faces.len(), cut.len()), (12, 10, 4));
    assert!(closed(&m));
    assert!((volume(&m) - 8.0).abs() < 1e-4);
    assert!(m.vertices[8..].iter().all(|v| (v.x + 0.5).abs() < 1e-5));
    assert_eq!(m.edge_loop(cut[0]).len(), 4);
    assert!(m.loop_cut(cut[0], 1.5).is_err());
}

#[test]
fn loop_cut_stops_at_other_faces_without_holes() {
    let mut m = cube();
    m.extrude(2, 1.0).unwrap();
    m.bevel(&[Edge::new(0, 1)], 0.2).unwrap();
    let edge = m.edges()[0];
    m.loop_cut(edge, 0.5).unwrap();
    assert!(closed(&m));
}

#[test]
fn bevel_one_some_and_all_edges() {
    let mut one = cube();
    one.bevel(&[Edge::new(4, 5)], 0.2).unwrap();
    assert_eq!((one.vertices.len(), one.faces.len()), (10, 7));
    assert!(closed(&one));
    assert!((volume(&one) - (8.0 - 0.04)).abs() < 1e-4);

    let mut two = cube();
    two.bevel(&[Edge::new(4, 5), Edge::new(5, 6)], 0.2).unwrap();
    assert!(closed(&two));

    let mut all = cube();
    all.bevel(&cube().edges(), 0.2).unwrap();
    assert_eq!((all.vertices.len(), all.faces.len()), (24, 26));
    assert!(closed(&all));
    assert!(volume(&all) < 8.0 && volume(&all) > 7.0);

    let mut wide = cube();
    assert!(wide.bevel(&cube().edges(), 1.5).is_err());
    assert_eq!(wide, cube());
}

#[test]
fn unwrap_cube_into_six_even_charts() {
    let mut m = cube();
    assert_eq!(m.unwrap_uv(66.0, &[]), 6);
    assert!(m.has_uvs());
    assert!(m.uvs.iter().flatten().flatten().all(|&c| (0.0..=1.0).contains(&c)));
    let area = |uv: &[[f32; 2]]| {
        (0..uv.len())
            .map(|i| {
                let (a, b) = (uv[i], uv[(i + 1) % uv.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            * 0.5
    };
    let first = area(&m.uvs[0]);
    assert!(first > 0.05 && m.uvs.iter().all(|uv| (area(uv) - first).abs() < 1e-5));
    let low: Vec<[f32; 2]> = m
        .uvs
        .iter()
        .map(|uv| uv.iter().fold([1.0f32, 1.0], |s, c| [s[0].min(c[0]), s[1].min(c[1])]))
        .collect();
    let side = first.sqrt();
    for (i, a) in low.iter().enumerate() {
        for b in &low[i + 1..] {
            assert!((a[0] - b[0]).abs() >= side || (a[1] - b[1]).abs() >= side, "charts overlap");
        }
    }
}

#[test]
fn seams_split_charts_and_uvs_follow_modifiers() {
    let mut m = cube().catmull_clark();
    let whole = m.clone().unwrap_uv(89.0, &[]);
    let seams = m.edges();
    assert!(m.unwrap_uv(89.0, &seams) == 24 && whole < 24);
    let stack = [Modifier::Mirror(Axis::X), Modifier::Subdivide { levels: 1 }];
    assert!(m.with_modifiers(&stack).has_uvs());
    let back = Mesh::from_obj(&m.to_obj()).unwrap();
    assert!(back.has_uvs());
    let same = back.uvs.iter().flatten().zip(m.uvs.iter().flatten());
    assert!(same.into_iter().all(|(a, b)| (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5));
    m.extrude(0, 0.1).unwrap();
    assert!(!m.has_uvs());
}

#[test]
fn primitives_are_closed_and_outward() {
    for (m, expected) in [
        (Mesh::cylinder(1.0, 1.0, 64), std::f32::consts::TAU),
        (Mesh::uv_sphere(1.0, 32, 64), 4.18879),
        (Mesh::torus(2.0, 0.5, 32, 64), 9.8696),
    ] {
        assert!(closed(&m));
        let v = volume(&m);
        assert!((v - expected).abs() < expected * 0.02, "{v} != {expected}");
    }
}

#[test]
fn solidify_closes_an_open_surface() {
    let plane = Mesh {
        vertices: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
        ],
        faces: vec![vec![0, 1, 2, 3]],
        uvs: Vec::new(),
    };
    let m = plane.solidify(0.25);
    assert!(closed(&m));
    assert!((volume(&m) - 0.25).abs() < 1e-5);
}

#[test]
fn fully_creased_cube_keeps_its_shape_over_levels() {
    let m = cube();
    let creases: Vec<_> = m.edges().iter().map(|e| (e.0, e.1, 1.0)).collect();
    let sharp = m.subdivide_creased(3, &creases);
    assert!(closed(&sharp));
    assert!((volume(&sharp) - 8.0).abs() < 1e-3, "{}", volume(&sharp));
}

#[test]
fn merge_by_distance_welds_touching_copies() {
    let mut m = cube().array(2, Vec3::new(2.0, 0.0, 0.0));
    assert_eq!(m.merge_by_distance(1e-4), 4);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 12));
}

#[test]
fn merge_by_distance_drops_collapsed_faces() {
    let mut m = cube();
    let mut apart = m.clone();
    assert_eq!(apart.merge_by_distance(0.0), 0);
    assert_eq!(apart, m);
    m.merge_by_distance(10.0);
    assert!(m.faces.is_empty() && m.vertices.is_empty());
}

#[test]
fn smooth_shrinks_a_solid_and_keeps_a_plane_flat() {
    let m = cube().subdivide(2);
    let s = m.smooth(0.5, 5);
    assert!(closed(&s) && volume(&s) < volume(&m) && volume(&s) > 0.0);
    assert_eq!(m.smooth(0.0, 5), m);
    let mut plane = cube();
    plane.faces = vec![plane.faces[2].clone()];
    let level = plane.vertices[plane.faces[0][0] as usize].y;
    let flat = plane.subdivide(2);
    assert!(flat.smooth(1.0, 3).faces.iter().flatten().all(|&i| (flat.smooth(1.0, 3).vertices[i as usize].y - level).abs() < 1e-5));
}

#[test]
fn displace_is_repeatable_and_bounded() {
    let m = cube().subdivide(3);
    let d = m.displace(0.1, 4.0);
    assert!(closed(&d));
    assert_eq!(d, m.displace(0.1, 4.0));
    assert!(m.vertices.iter().zip(&d.vertices).all(|(a, b)| (*a - *b).length() <= 0.1001));
    assert!(d != m);
    assert_eq!(m.displace(0.0, 4.0), m);
    assert!(volume(&m.displace(0.1, 0.0)) > volume(&m));
}

#[test]
fn decimate_keeps_a_closed_shape() {
    let m = Mesh::uv_sphere(1.0, 24, 32);
    let triangles: usize = m.faces.iter().map(|f| f.len() - 2).sum();
    let d = m.decimate(0.4);
    assert!(closed(&d));
    assert!(d.faces.len() <= triangles / 2, "{} of {triangles}", d.faces.len());
    assert!((volume(&d) - volume(&m)).abs() < volume(&m) * 0.1);
    assert_eq!(m.decimate(1.0), m);
    let least = cube().decimate(0.0);
    assert!(closed(&least) && least.faces.len() >= 4);
}

fn moved(x: f32, y: f32, z: f32) -> Mesh {
    let mut m = cube();
    m.vertices.iter_mut().for_each(|p| *p += Vec3::new(x, y, z));
    m
}

fn combine(other: &Mesh, operation: Boolean) -> Mesh {
    cube().boolean(other, operation).unwrap()
}

fn check(m: &Mesh, expected: f32) {
    assert!(closed(m), "open: {} faces", m.faces.len());
    assert!((volume(m) - expected).abs() < 1e-2, "volume {} not {expected}", volume(m));
}

#[test]
fn boolean_overlapping_corners() {
    let other = moved(1.0, 1.0, 1.0);
    check(&combine(&other, Boolean::Union), 15.0);
    check(&combine(&other, Boolean::Difference), 7.0);
    check(&combine(&other, Boolean::Intersect), 1.0);
}

#[test]
fn boolean_coplanar_and_touching_faces() {
    let half = moved(1.0, 0.0, 0.0);
    check(&combine(&half, Boolean::Union), 12.0);
    check(&combine(&half, Boolean::Difference), 4.0);
    check(&combine(&half, Boolean::Intersect), 4.0);
    check(&combine(&moved(2.0, 0.0, 0.0), Boolean::Union), 16.0);
}

#[test]
fn boolean_identical_disjoint_and_contained() {
    check(&combine(&cube(), Boolean::Union), 8.0);
    check(&combine(&cube(), Boolean::Intersect), 8.0);
    assert!(volume(&combine(&cube(), Boolean::Difference)).abs() < 1e-3);
    let far = moved(5.0, 0.0, 0.0);
    check(&combine(&far, Boolean::Union), 16.0);
    check(&combine(&far, Boolean::Difference), 8.0);
    assert!(combine(&far, Boolean::Intersect).faces.is_empty());
    let small = Mesh::cube(Vec3::new(0.5, 0.5, 0.5));
    check(&combine(&small, Boolean::Difference), 7.0);
    check(&combine(&small, Boolean::Intersect), 1.0);
    assert!(cube().boolean(&Mesh::default(), Boolean::Union).is_err());
}

#[test]
fn boolean_cuts_a_sphere_from_a_cube() {
    let ball = Mesh::uv_sphere(1.3, 12, 16);
    let cut = combine(&ball, Boolean::Difference);
    let kept = combine(&ball, Boolean::Intersect);
    assert!((volume(&cut) + volume(&kept) - 8.0).abs() < 0.05);
    assert!(volume(&cut) > 0.5 && volume(&kept) > 4.0);
}
