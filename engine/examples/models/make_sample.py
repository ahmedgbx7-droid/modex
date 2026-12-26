"""Writes sample.gltf, laid out like a Blender export: cubes, floor, camera, sun."""
import base64, json, pathlib, struct

faces = [((1,0,0),(0,1,0),(0,0,1)), ((-1,0,0),(0,0,1),(0,1,0)), ((0,1,0),(0,0,1),(1,0,0)),
         ((0,-1,0),(1,0,0),(0,0,1)), ((0,0,1),(1,0,0),(0,1,0)), ((0,0,-1),(0,1,0),(1,0,0))]
pos, nor, idx = [], [], []
for n, u, v in faces:
    first = len(pos)
    for a, b in ((-1,-1), (1,-1), (1,1), (-1,1)):
        pos.append([0.5 * (n[i] + a * u[i] + b * v[i]) for i in range(3)])
        nor.append(n)
    idx += [first, first+1, first+2, first, first+2, first+3]
data = b"".join(struct.pack("<3f", *p) for p in pos + nor) + struct.pack("<36H", *idx)
material = lambda c, m, r: {"pbrMetallicRoughness": {"baseColorFactor": c + [1], "metallicFactor": m, "roughnessFactor": r}}
cube = lambda i: {"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": i}]}
gltf = {
    "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0, 1, 2, 3, 4]}],
    "nodes": [
        {"mesh": 0, "translation": [0, -0.1, 0], "scale": [8, 0.2, 8]},
        {"mesh": 1, "translation": [-0.8, 0.5, 0], "rotation": [0, 0.3827, 0, 0.9239]},
        {"mesh": 2, "translation": [0.8, 0.5, 0.3]},
        {"camera": 0, "translation": [0, 2.2, 5], "rotation": [-0.1736, 0, 0, 0.9848]},
        {"rotation": [-0.4545, 0.1746, 0.0906, 0.8688], "extensions": {"KHR_lights_punctual": {"light": 0}}},
    ],
    "cameras": [{"type": "perspective", "perspective": {"yfov": 0.6, "znear": 0.1}}],
    "extensionsUsed": ["KHR_lights_punctual"],
    "extensions": {"KHR_lights_punctual": {"lights": [{"type": "directional", "intensity": 2000}]}},
    "materials": [material([0.5, 0.5, 0.5], 0, 0.8), material([0.8, 0.1, 0.1], 0, 0.4), material([1, 0.77, 0.34], 1, 0.15)],
    "meshes": [cube(0), cube(1), cube(2)],
    "accessors": [
        {"bufferView": 0, "componentType": 5126, "count": 24, "type": "VEC3"},
        {"bufferView": 1, "componentType": 5126, "count": 24, "type": "VEC3"},
        {"bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR"}],
    "bufferViews": [{"buffer": 0, "byteLength": 288}, {"buffer": 0, "byteOffset": 288, "byteLength": 288},
                    {"buffer": 0, "byteOffset": 576, "byteLength": 72}],
    "buffers": [{"byteLength": len(data), "uri": "data:application/octet-stream;base64," + base64.b64encode(data).decode()}],
}
pathlib.Path(__file__).with_name("sample.gltf").write_text(json.dumps(gltf))
