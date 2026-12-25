"""Cycles product studio. Model coordinates +X right, +Y down, +Z up."""

import math
from functools import lru_cache
from math import cos, sin, tau

import bpy

M = {}


def material(name, color, rough=0.43, metal=0.0, grain=0.0, coat=0.0, transmission=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    tree = m.node_tree
    bs = tree.nodes["Principled BSDF"]
    rgb = tuple(
        ((int(color[i : i + 2], 16) / 255 + 0.055) / 1.055) ** 2.4 for i in (0, 2, 4)
    )
    m.diffuse_color = (*rgb, 1)
    for k, v in [
        ("Base Color", (*rgb, 1)),
        ("Roughness", rough),
        ("Metallic", metal),
        ("Coat Weight", coat),
        ("Coat Roughness", 0.21),
        ("Transmission Weight", transmission),
    ]:
        bs.inputs[k].default_value = v
    if grain:
        tex = tree.nodes.new("ShaderNodeTexNoise")
        tex.location = (-660, -110)
        coord = tree.nodes.new("ShaderNodeTexCoord")
        # Grain must survive reduction to the delivered pixel pitch.
        tex.inputs["Scale"].default_value = 0.94 if metal else 1.23
        ramp = tree.nodes.new("ShaderNodeValToRGB")
        ramp.location = (-300, 215)
        ramp.color_ramp.elements[0].position = 0.23
        ramp.color_ramp.elements[1].position = 0.77
        for stop, weight in zip(ramp.color_ramp.elements, (0.84, 1.16)):
            stop.color = (*[min(1, v * weight) for v in rgb], 1)
        tree.links.new(tex.outputs["Fac"], ramp.inputs["Fac"])
        tree.links.new(ramp.outputs["Color"], bs.inputs["Base Color"])
        if name in ("Aluminium", "Graphite", "Nickel"):
            brush = tree.nodes.new("ShaderNodeVectorMath")
            brush.operation = "MULTIPLY"
            brush.inputs[1].default_value = (0.19, 2.65, 1.1)
            brush.location = (-865, -395)
            tree.links.new(coord.outputs["Object"], brush.inputs[0])
            tree.links.new(brush.outputs["Vector"], tex.inputs["Vector"])
        tex.inputs["Detail"].default_value = 3

        coord.location = (-930, -110)
        if not tex.inputs["Vector"].is_linked:
            tree.links.new(coord.outputs["Object"], tex.inputs["Vector"])
        bump = tree.nodes.new("ShaderNodeBump")
        bump.location = (-280, -120)
        bump.inputs["Strength"].default_value = grain
        bump.inputs["Distance"].default_value = 0.15
        tree.links.new(tex.outputs["Fac"], bump.inputs["Height"])
        tree.links.new(bump.outputs["Normal"], bs.inputs["Normal"])
    M[name] = m
    return m


def palette():
    material("Carbon ABS", "24272e", 0.345, 0, 0.33, 0.085)
    material("Rubber", "101216", 0.63, 0, 0.54)
    material("Grip", "303338", 0.5, 0, 0.4)
    material("Graphite", "626975", 0.29, 0.87, 0.17)
    face = material("Turned", "555b62", 0.34, 0.93, 0.085)
    tree = face.node_tree
    tangent = tree.nodes.new("ShaderNodeTangent")
    tangent.direction_type = "RADIAL"
    tangent.axis = "Z"
    tangent.location = (-310, -535)
    shader = tree.nodes.get("Principled BSDF")
    shader.inputs["Anisotropic"].default_value = 0.74
    tree.links.new(tangent.outputs["Tangent"], shader.inputs["Tangent"])
    material("Aluminium", "a6abae", 0.25, 0.94, 0.135)
    material("Nickel", "d2d1cc", 0.183, 0.96, 0.071)
    material("Solder", "b9b9b8", 0.32, 0.84, 0.23)
    material("ENIG", "f3b84d", 0.29, 0.89, 0.11)
    material("Copper", "bf743b", 0.31, 0.76)
    material("Bakelite", "54291c", 0.44, 0, 0.25)
    material("Black mask", "101616", 0.42, 0.14, 0.105, 0.05)
    material("Glass edge", "796b4c", 0.53, 0, 0.26)
    material("Under mask", "212925", 0.36, 0.18, 0.10)
    material("Epoxy", "212225", 0.61, 0, 0.52)
    material("Laser", "7d8282", 0.66, 0, 0.11)
    material("Silk", "d2d2c9", 0.57, 0, 0.075)
    material("Ceramic", "af8252", 0.48)
    material("Cap", "b31611", 0.293, 0, 0.16, 0.26)
    material("Lens", "68ae85", 0.19, 0, 0, 0.19, 0.82)
    material("Resin", "416350", 0.29, 0.12)
    material("Polymer", "dedaca", 0.36)
    material("Oxide", "08090a", 0.64)


def reflection_cards(world):
    # A photographic tent seen in polished surfaces, including the lower
    # hemisphere reflected in near-vertical metal. No HDRI or camera backdrop.
    world.use_nodes = True
    tree = world.node_tree

    def node(kind, x, y):
        n = tree.nodes.new("ShaderNode" + kind)
        n.location = (x, y)
        return n

    def connect(src, dst):
        tree.links.new(src, dst)

    coord = node("TexCoord", -1300, 0)
    direction = node("VectorMath", -1050, 0)
    direction.operation = "DOT_PRODUCT"
    direction.inputs[1].default_value = (0.942, 0.251, 0.224)
    connect(coord.outputs["Normal"], direction.inputs[0])
    scalar = node("MapRange", -820, 0)
    scalar.inputs["From Min"].default_value = -1.0
    connect(direction.outputs["Value"], scalar.inputs["Value"])
    grade = node("ValToRGB", -595, 0)
    ramp = grade.color_ramp
    ramp.interpolation = "EASE"
    ramp.elements[0].color = (0.08, 0.09, 0.1, 1)
    ramp.elements[1].color = (0.15, 0.15, 0.15, 1)
    for pos, power in [
        (0.075, 0.25),
        (0.119, 2.6),
        (0.18, 1.8),
        (0.204, 0.03),
        (0.28, 0.03),
        (0.32, 0.46),
        (0.46, 0.12),
        (0.51, 0.018),
        (0.56, 0.023),
        (0.59, 0.33),
        (0.685, 0.04),
        (0.73, 2.35),
        (0.77, 0.65),
        (0.805, 0.04),
        (0.86, 0.045),
        (0.93, 1.3),
    ]:
        ramp.elements.new(pos).color = (power * 0.74, power * 0.77, power * 0.81, 1.0)
    connect(scalar.outputs["Result"], grade.inputs["Fac"])
    path = node("LightPath", -600, 390)
    mix = node("MixRGB", -280, 40)
    mix.inputs[1].default_value = (0.06, 0.064, 0.076, 1)
    connect(path.outputs["Is Glossy Ray"], mix.inputs[0])
    connect(grade.outputs[0], mix.inputs[2])
    connect(mix.outputs[0], tree.nodes.get("Background").inputs["Color"])


def setup(width, height, res, scale, samples, cpu):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    M.clear()
    cube.cache_clear()
    palette()
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.unit_settings.system = "METRIC"
    s.unit_settings.scale_length = scale * 0.001
    s.unit_settings.length_unit = "MILLIMETERS"
    s.cycles.samples = samples
    s.cycles.seed = 184
    s.cycles.max_bounces = 5
    s.cycles.transparent_max_bounces = 6
    s.cycles.use_denoising = True
    s.cycles.use_adaptive_sampling = True
    s.cycles.adaptive_threshold = 0.018
    s.render.film_transparent = True
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.render.image_settings.color_depth = "16"
    s.render.resolution_x = res[0]
    s.render.resolution_y = res[1]
    s.render.resolution_percentage = 100
    s.view_settings.view_transform = "AgX"
    s.view_settings.exposure = 0.55
    s.view_settings.look = "AgX - Medium High Contrast"
    s.world = bpy.data.worlds.new("Softbox surround")
    s.world.color = (0.058, 0.064, 0.076)
    reflection_cards(s.world)
    s.render.threads_mode = "FIXED"
    s.render.threads = 6
    backend = "CPU"
    if not cpu:
        pref = bpy.context.preferences.addons["cycles"].preferences
        for kind in ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI"):
            try:
                pref.compute_device_type = kind
                pref.refresh_devices()
                for d in pref.devices:
                    d.use = d.type == kind
                active = [d.name for d in pref.devices if d.use]
                if active:
                    s.cycles.device = "GPU"
                    backend = kind + " / " + ", ".join(active)
                    break
            except (TypeError, RuntimeError):
                continue
    camera = bpy.data.cameras.new("Normal orthographic")
    camera.type = "ORTHO"
    camera.ortho_scale = max(width, height)
    camera.clip_end = 5000
    s.camera = put(camera, "Camera", 0, 0, 1000)
    # Large fixed angular sources maintain constant irradiance and penumbra.
    for name, location, size, power, color in [
        ("Northwest softbox", (-530, -585, 740), (675, 392), 1290000, (1, 0.956, 0.90)),
        ("Side card", (-690, 430, 190), (420, 830), 130000, (0.97, 0.99, 1)),
        ("Cool bounce", (540, 180, 470), (530, 610), 290000, (0.81, 0.89, 1)),
        ("Strip rim", (180, -260, 380), (620, 88), 112000, (0.94, 0.97, 1)),
        ("Silver card", (-142, -52, 760), (124, 570), 91800, (1, 1, 1)),
    ]:
        light = bpy.data.lights.new(name, "AREA")
        light.shape = "RECTANGLE"
        light.size, light.size_y = size
        light.energy = power * 4.4
        light.color = color
        obj = put(light, name, *location)
        obj.rotation_euler = (-obj.location).to_track_quat("-Z", "Y").to_euler()
    return backend


def put(data, name, x, y, z):
    o = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(o)
    o.location = (x, -y, z)
    return o


def mesh(name, vertices, faces, mat, bev=0, smooth=False):
    me = bpy.data.meshes.new(name)
    me.from_pydata(vertices, [], faces)
    me.update()
    me.materials.append(M[mat])
    if smooth:
        for f in me.polygons:
            f.use_smooth = True
    return me


def bevel(o, d):
    if d:
        b = o.modifiers.new("Machined edge", "BEVEL")
        b.width = d
        b.segments = 3
        b.harden_normals = True
        n = o.modifiers.new("Face normals", "WEIGHTED_NORMAL")
        n.keep_sharp = True
    return o


@lru_cache(None)
def cube(w, h, t, mat):
    return mesh(
        mat,
        [
            (i * w / 2, j * h / 2, k * t / 2)
            for k in (-1, 1)
            for j in (-1, 1)
            for i in (-1, 1)
        ],
        [
            (0, 2, 3, 1),
            (4, 5, 7, 6),
            (0, 1, 5, 4),
            (1, 3, 7, 5),
            (3, 2, 6, 7),
            (2, 0, 4, 6),
        ],
        mat,
    )


def box(x, y, z, w, h, t, m, b=0.0, rot=0, name=None):
    o = put(cube(w, h, t, m), name or m, x, y, z)
    o.rotation_euler.z = rot
    return bevel(o, b)


def lathe(x, y, profile, m, n=96, flutes=0, amp=0, name=None, smooth=True, phase=0):
    # Profiles go up the outside and return down the inner wall.
    v = []
    f = []
    # A closed cap gets one axial vertex. A tube keeps its bore.
    loops = []
    for r, z in profile:
        loop = []
        on_axis = r <= 0.01
        for i in range(1 if on_axis else n):
            a = tau * i / n + phase
            rr = 0 if on_axis else r
            if flutes and r > profile[0][0] - 0.1:
                rr += amp * cos(a * flutes)
            loop.append(len(v))
            v.append((rr * cos(a), rr * sin(a), z))
        loops.append(loop)
    for lower, upper in zip(loops, loops[1:] + loops[:1]):
        if len(lower) == len(upper) == 1:
            continue
        for i in range(n):
            q = (i + 1) % n
            if len(upper) == 1:
                f.append((lower[i], lower[q], upper[0]))
            elif len(lower) == 1:
                f.append((lower[0], upper[q], upper[i]))
            else:
                f.append((lower[i], lower[q], upper[q], upper[i]))
    data = mesh(name or m, v, f, m, smooth=smooth)
    return put(data, name or m, x, y, 0)


def ring(x, y, z, r, inside, t, m, b=0.25, n=72):
    b = min(b, t * 0.43, (r - inside) * 0.35)
    if inside <= 0.01:
        return lathe(
            x,
            y,
            [
                (r, z - t / 2),
                (r, z + t / 2 - b),
                (r - 0.3 * b, z + t / 2 - 0.22 * b),
                (r - b, z + t / 2),
                (r * 0.52, z + t / 2),
                (0, z + t / 2),
                (0, z - t / 2),
            ],
            m,
            n,
            smooth=n > 12,
        )
    return lathe(
        x,
        y,
        [
            (r, z - t / 2),
            (r, z + t / 2 - b),
            (r - b * 0.3, z + t / 2 - b * 0.22),
            (r - b, z + t / 2),
            (inside + b, z + t / 2),
            (inside, z + t / 2 - b),
            (inside, z - t / 2),
        ],
        m,
        n,
        smooth=n > 12,
    )


def disc(x, y, z, r, t, m, b=0.3, n=72):
    return ring(x, y, z, r, 0.003, t, m, b, n)


def stripe(x, y, u, v, z, w, t, m):
    return box(
        (x + u) / 2,
        (y + v) / 2,
        z,
        math.hypot(u - x, v - y),
        w,
        t,
        m,
        0,
        math.atan2(y - v, u - x),
    )


def mark(x, y, z, txt, sz, m="Silk", angle=0):
    c = bpy.data.curves.new(txt, "FONT")
    c.body = txt
    c.align_x = "CENTER"
    c.align_y = "CENTER"
    c.size = sz
    c.resolution_u = 5
    c.materials.append(M[m])
    o = put(c, txt, x, y, z)
    o.rotation_euler.z = angle
    return o
