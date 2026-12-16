# NovelStudio - bộ nối Blender (chạy BÊN TRONG Blender: blender -b --factory-startup -P dung_canh.py -- canh.json thu_muc_ra)
# Tệp này chỉ dựng đúng những gì canh.json ghi: mọi phép tính (vị trí máy, tiêu cự, ánh sáng, màu, khung hình)
# đã làm sẵn trong Rust (src/dung_3d.rs). Blender chỉ có API Python nên phần này buộc là Python, giữ ở mức tối thiểu.
# Không đọc mạng, không chạy mã ngoài, chỉ ghi ảnh PNG vào thu_muc_ra.
import json
import os
import sys

import bpy
from mathutils import Euler, Quaternion, Vector

CANH_BAO = []
DA_NAP = []


def doc_tham_so():
    a = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if len(a) != 2:
        raise SystemExit("can 2 tham so: canh.json thu_muc_ra")
    return a[0], a[1]


def xoa_canh():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    for kho in (bpy.data.meshes, bpy.data.materials, bpy.data.lights, bpy.data.cameras, bpy.data.worlds, bpy.data.actions):
        for x in list(kho):
            kho.remove(x)


def chon_dong_co(scene, muon):
    # Tên engine đổi giữa các bản Blender (4.0-4.1: BLENDER_EEVEE, 4.2-4.x: BLENDER_EEVEE_NEXT, 5.x: BLENDER_EEVEE).
    thu = [muon]
    if muon.startswith("BLENDER_EEVEE"):
        thu += ["BLENDER_EEVEE_NEXT", "BLENDER_EEVEE"]
    thu += ["CYCLES"]
    for ten in thu:
        try:
            scene.render.engine = ten
            return ten
        except TypeError:
            continue
    return scene.render.engine


def vat_lieu(ten, mau, phat_sang=0.0):
    m = bpy.data.materials.new(ten)
    m.use_nodes = True
    p = m.node_tree.nodes.get("Principled BSDF")
    if p is not None:
        p.inputs["Base Color"].default_value = (mau[0], mau[1], mau[2], 1.0)
        p.inputs["Roughness"].default_value = 0.6
        if phat_sang > 0:
            for k in ("Emission Color", "Emission"):
                if k in p.inputs:
                    p.inputs[k].default_value = (mau[0], mau[1], mau[2], 1.0)
                    break
            if "Emission Strength" in p.inputs:
                p.inputs["Emission Strength"].default_value = phat_sang
    return m


def gan(obj, m):
    obj.data.materials.append(m)


def khoi_hop(ten, vi_tri, kich_thuoc, mau):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=vi_tri)
    o = bpy.context.active_object
    o.name = ten
    o.scale = kich_thuoc
    gan(o, vat_lieu(ten, mau))
    return o


def nap_mo_hinh(k, goc):
    """Nhập mô hình GLB/glTF của nhân vật, đặt chân chạm sàn, cao đúng cao_m, gắn vào goc.
    Trả về False nếu nhập lỗi (animatic dùng khối thay thế, ghi lý do vào xong.json)."""
    truoc = set(bpy.data.objects)
    try:
        bpy.ops.import_scene.gltf(filepath=k["mo_hinh"]["tep"])
    except Exception as e:  # noqa: BLE001 - mọi lỗi nhập đều quay về khối thay thế
        dong = [d.strip() for d in str(e).splitlines() if "Error" in d]
        CANH_BAO.append(f"{k['ten']}: không nhập được mô hình 3D ({dong[-1] if dong else e})")
        return False
    moi = [o for o in bpy.data.objects if o not in truoc]
    luoi = [o for o in moi if o.type == "MESH"]
    if not luoi:
        CANH_BAO.append(f"{k['ten']}: tệp mô hình không có lưới (mesh)")
        for o in moi:
            bpy.data.objects.remove(o, do_unlink=True)
        return False
    bpy.context.view_layer.update()
    diem = [o.matrix_world @ Vector(g) for o in luoi for g in o.bound_box]
    zmin = min(p.z for p in diem)
    zmax = max(p.z for p in diem)
    cx = (min(p.x for p in diem) + max(p.x for p in diem)) / 2
    cy = (min(p.y for p in diem) + max(p.y for p in diem)) / 2
    ty_le = k["cao_m"] / max(zmax - zmin, 1e-6)
    goc_nhap = [o for o in moi if o.parent is None or o.parent not in moi]
    for o in goc_nhap:
        o.location = ((o.location.x - cx) * ty_le, (o.location.y - cy) * ty_le, (o.location.z - zmin) * ty_le)
        o.scale = (o.scale.x * ty_le, o.scale.y * ty_le, o.scale.z * ty_le)
        o.parent = goc
    DA_NAP.append(k["ten"])
    return True


def nhan_vat(k):
    cao = k["cao_m"]
    x, y, z = k["vi_tri"]
    if "mo_hinh" in k:
        bpy.ops.object.empty_add(location=(0, 0, 0))
        goc = bpy.context.active_object
        goc.name = k["ten"]
        if nap_mo_hinh(k, goc):
            goc.location = (x, y, z)
            goc.rotation_euler = Euler((0.0, 0.0, k["huong_rad"]))
            for kf in k.get("di_chuyen", []):
                goc.location = kf["vi_tri"]
                goc.keyframe_insert("location", frame=kf["khung"])
            return goc
        bpy.data.objects.remove(goc, do_unlink=True)
    m = vat_lieu(k["ten"], k["mau"])
    bpy.ops.mesh.primitive_cylinder_add(radius=cao * 0.13, depth=cao * 0.78, location=(x, y, z + cao * 0.39))
    than = bpy.context.active_object
    than.name = k["ten"] + "_than"
    gan(than, m)
    bpy.ops.mesh.primitive_uv_sphere_add(radius=cao * 0.11, location=(x, y, z + cao * 0.89))
    dau = bpy.context.active_object
    dau.name = k["ten"] + "_dau"
    gan(dau, m)
    # Mũi chỉ hướng nhìn (để đọc được hướng nhân vật trong animatic).
    bpy.ops.mesh.primitive_cone_add(radius1=cao * 0.03, depth=cao * 0.08, location=(x, y, z + cao * 0.89))
    mui = bpy.context.active_object
    mui.name = k["ten"] + "_huong"
    gan(mui, vat_lieu(k["ten"] + "_huong", (0.05, 0.05, 0.05)))
    bpy.ops.object.empty_add(location=(x, y, z))
    goc = bpy.context.active_object
    goc.name = k["ten"]
    for o in (than, dau, mui):
        o.parent = goc
        o.location = (o.location[0] - x, o.location[1] - y, o.location[2] - z)
    mui.rotation_euler = Euler((1.5708, 0.0, 0.0))
    mui.location = (0.0, cao * 0.11, cao * 0.89)
    goc.rotation_euler = Euler((0.0, 0.0, k["huong_rad"]))
    for kf in k.get("di_chuyen", []):
        goc.location = kf["vi_tri"]
        goc.keyframe_insert("location", frame=kf["khung"])
    return goc


def den(d):
    ld = bpy.data.lights.new(d["ten"], type=d["loai"])
    ld.color = d["mau"]
    ld.energy = d["nang_luong"]
    if d["loai"] == "AREA":
        ld.size = d.get("kich_thuoc", 2.0)
    if d["loai"] == "SUN" and hasattr(ld, "angle"):
        ld.angle = 0.05
    o = bpy.data.objects.new(d["ten"], ld)
    bpy.context.scene.collection.objects.link(o)
    o.location = d["vi_tri"]
    huong = Vector(d["nhin"]) - Vector(d["vi_tri"])
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = huong.to_track_quat("-Z", "Y")
    return o


def the_gioi(w):
    wd = bpy.data.worlds.new("the_gioi")
    wd.use_nodes = True
    bg = wd.node_tree.nodes.get("Background")
    bg.inputs[0].default_value = (w["mau"][0], w["mau"][1], w["mau"][2], 1.0)
    bg.inputs[1].default_value = w["cuong_do"]
    bpy.context.scene.world = wd


def may_quay(c):
    cd = bpy.data.cameras.new("may")
    cd.sensor_fit = "HORIZONTAL"
    cd.sensor_width = c["cam_bien_mm"]
    cd.clip_start = 0.05
    cd.clip_end = 2000.0
    cd.dof.use_dof = c["dof"]
    cd.dof.aperture_fstop = c["fstop"]
    o = bpy.data.objects.new("may", cd)
    bpy.context.scene.collection.objects.link(o)
    bpy.context.scene.camera = o
    o.rotation_mode = "QUATERNION"
    truoc = None
    for kf in c["khoa"]:
        f = kf["khung"]
        o.location = kf["vi_tri"]
        huong = Vector(kf["nhin"]) - Vector(kf["vi_tri"])
        q = huong.to_track_quat("-Z", "Y")
        if kf["nghieng_rad"]:
            q = q @ Quaternion((0.0, 0.0, 1.0), kf["nghieng_rad"])
        if truoc is not None:
            q.make_compatible(truoc)
        truoc = q.copy()
        o.rotation_quaternion = q
        cd.lens = kf["ong_kinh_mm"]
        cd.dof.focus_distance = max(0.1, huong.length)
        o.keyframe_insert("location", frame=f)
        o.keyframe_insert("rotation_quaternion", frame=f)
        cd.keyframe_insert("lens", frame=f)
        cd.dof.keyframe_insert("focus_distance", frame=f)
    return o


def dung_shot(cfg, sh, ra):
    xoa_canh()
    scene = bpy.context.scene
    dong_co = chon_dong_co(scene, cfg["dong_co"])
    r = scene.render
    r.resolution_x = cfg["rong"]
    r.resolution_y = cfg["cao"]
    r.resolution_percentage = 100
    r.fps = cfg["fps"]
    r.image_settings.file_format = "PNG"
    r.film_transparent = False
    if dong_co == "CYCLES":
        scene.cycles.samples = cfg["mau"]
        scene.cycles.device = "CPU"
    elif hasattr(scene, "eevee") and hasattr(scene.eevee, "taa_render_samples"):
        scene.eevee.taa_render_samples = cfg["mau"]
    scene.frame_start = 1
    scene.frame_end = sh["so_khung"]
    the_gioi(sh["the_gioi"])
    s = sh["san"]
    bpy.ops.mesh.primitive_plane_add(size=s["kich_thuoc"], location=(0, 0, 0))
    gan(bpy.context.active_object, vat_lieu("san", s["mau"]))
    for k in sh["khoi"]:
        if k["loai"] == "nhan_vat":
            nhan_vat(k)
        else:
            khoi_hop(k["ten"], k["vi_tri"], k["kich_thuoc"], k["mau"])
    for d in sh["den"]:
        den(d)
    may_quay(sh["camera"])
    thu_muc = os.path.join(ra, sh["ma_shot"])
    os.makedirs(thu_muc, exist_ok=True)
    r.filepath = os.path.join(thu_muc, "f_####")
    bpy.ops.render.render(animation=True)
    return dong_co


def main():
    canh, ra = doc_tham_so()
    with open(canh, encoding="utf-8") as f:
        kh = json.load(f)
    cfg = kh["khung"]
    ket = []
    for sh in kh["shots"]:
        dong_co = dung_shot(cfg, sh, ra)
        ket.append({"ma_shot": sh["ma_shot"], "so_khung": sh["so_khung"], "dong_co": dong_co})
    with open(os.path.join(ra, "xong.json"), "w", encoding="utf-8") as f:
        json.dump({"blender": bpy.app.version_string, "shots": ket, "canh_bao": CANH_BAO, "mo_hinh_da_nap": DA_NAP}, f, ensure_ascii=False)


main()
