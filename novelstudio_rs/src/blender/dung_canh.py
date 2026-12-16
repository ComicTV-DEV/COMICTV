# NovelStudio - bộ nối Blender (chạy BÊN TRONG Blender: blender -b --factory-startup -P dung_canh.py -- canh.json thu_muc_ra)
# Tệp này chỉ dựng đúng những gì canh.json ghi: mọi phép tính (vị trí máy, tiêu cự, ánh sáng, màu, khung hình)
# đã làm sẵn trong Rust (src/dung_3d.rs). Blender chỉ có API Python nên phần này buộc là Python, giữ ở mức tối thiểu.
# Không đọc mạng, không chạy mã ngoài, chỉ ghi ảnh PNG vào thu_muc_ra.
# Giai đoạn 4: miệng theo khẩu hình (Rhubarb), động tác của mô hình có xương, render Cycles bằng card đồ họa.
import json
import os
import sys

import bpy
from mathutils import Euler, Quaternion, Vector

CANH_BAO = []
DA_NAP = []
KHAU_HINH = []
DONG_TAC = []
# Độ mở miệng (0..1) theo hình miệng của Rhubarb: A khép môi (M/B/P), B răng (K/S/T), C mở vừa (E), D mở to (A),
# E tròn (O), F chu môi (U/W), G răng chạm môi (F/V), H lưỡi (L), X nghỉ.
MO_MIENG = {"X": 0.0, "A": 0.05, "B": 0.3, "C": 0.6, "D": 1.0, "E": 0.5, "F": 0.25, "G": 0.15, "H": 0.4}


def doc_tham_so():
    a = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if len(a) != 2:
        raise SystemExit("can 2 tham so: canh.json thu_muc_ra")
    # Đường dẫn tuyệt đối: Blender trên Windows hiểu đường dẫn tương đối theo gốc ổ đĩa, không theo thư mục hiện tại.
    return os.path.abspath(a[0]), os.path.abspath(a[1])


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


def chon_thiet_bi(scene, muon):
    """Cycles trên card đồ họa nếu được yêu cầu và máy có; không có thì CPU (ghi cảnh báo). Trả về tên đã dùng."""
    scene.cycles.device = "CPU"
    if muon != "GPU":
        return "CPU"
    try:
        pref = bpy.context.preferences.addons["cycles"].preferences
    except KeyError:
        CANH_BAO.append("không mở được cài đặt Cycles, render bằng CPU")
        return "CPU"
    for loai in ("OPTIX", "CUDA", "HIP", "ONEAPI", "METAL"):
        try:
            pref.compute_device_type = loai
        except TypeError:
            continue
        pref.get_devices()
        gpu = [d for d in pref.devices if d.type == loai]
        if gpu:
            for d in pref.devices:
                d.use = d.type == loai
            scene.cycles.device = "GPU"
            return f"GPU {loai}: " + ", ".join(d.name for d in gpu)
    CANH_BAO.append("không thấy card đồ họa dùng được cho Cycles, render bằng CPU")
    return "CPU"


def fcurves_cua(action):
    """F-curve của một action: Blender 4.x có action.fcurves; 5.x dùng action nhiều lớp (layers/channelbags)."""
    if action is None:
        return []
    if hasattr(action, "fcurves"):
        return list(action.fcurves)
    ra = []
    for lop in getattr(action, "layers", []):
        for st in lop.strips:
            for cb in getattr(st, "channelbags", []):
                ra += list(cb.fcurves)
    return ra


def khoa_hang(o, duong):
    """Khẩu hình đổi tức thì theo khung, không nội suy giữa hai hình miệng."""
    ad = o.animation_data
    if ad is None or ad.action is None:
        return
    for fc in fcurves_cua(ad.action):
        if fc.data_path.startswith(duong):
            for p in fc.keyframe_points:
                p.interpolation = "CONSTANT"


def mieng_khoi(k, goc, cao):
    """Khối thay thế: miệng là một khối dẹt trước mặt, cao theo độ mở của từng hình miệng."""
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0))
    m = bpy.context.active_object
    m.name = k["ten"] + "_mieng"
    gan(m, vat_lieu(m.name, (0.35, 0.02, 0.03)))
    m.parent = goc
    m.location = (0.0, cao * 0.1, cao * 0.85)
    rong = cao * 0.08
    for c in k["khau_hinh"]:
        m.scale = (rong, cao * 0.01, max(cao * 0.004, cao * 0.05 * MO_MIENG.get(c["hinh"], 0.0)))
        m.keyframe_insert("scale", frame=c["khung"])
    khoa_hang(m, "scale")
    KHAU_HINH.append(k["ten"])


def mieng_mo_hinh(k, moi):
    """Mô hình GLB: bật shape key cùng tên hình miệng (A, mouth_A, viseme_A, ... không phân biệt hoa thường)."""
    for o in moi:
        sk = getattr(getattr(o, "data", None), "shape_keys", None)
        if sk is None:
            continue
        theo_hinh = {}
        for kb in sk.key_blocks:
            ten = kb.name.lower()
            for h in MO_MIENG:
                if ten in (h.lower(), f"mouth_{h.lower()}", f"viseme_{h.lower()}", f"mouth{h.lower()}"):
                    theo_hinh[h] = kb
        if not theo_hinh:
            continue
        for c in k["khau_hinh"]:
            for h, kb in theo_hinh.items():
                kb.value = 1.0 if h == c["hinh"] else 0.0
                kb.keyframe_insert("value", frame=c["khung"])
        ad = sk.animation_data
        if ad is not None and ad.action is not None:
            for fc in fcurves_cua(ad.action):
                for p in fc.keyframe_points:
                    p.interpolation = "CONSTANT"
        KHAU_HINH.append(k["ten"])
        return
    CANH_BAO.append(f"{k['ten']}: mô hình không có shape key khẩu hình (A..H, X), miệng đứng yên")


def chay_dong_tac(k, moi, act_moi):
    """Mô hình có xương: chạy lặp động tác chọn trong Bible (dong_tac), không chọn thì động tác đầu tiên."""
    xuong = [o for o in moi if o.type == "ARMATURE"]
    if not xuong:
        return
    ten_muon = k["mo_hinh"].get("dong_tac") or ""
    cac = []
    for o in xuong:
        ad = o.animation_data
        if ad is not None:
            if ad.action is not None:
                cac.append(ad.action)
            for t in ad.nla_tracks:
                cac += [st.action for st in t.strips if st.action is not None]
    if not cac:
        # Chỉ nhận động tác ĐI KÈM tệp vừa nhập và nhắm vào xương của mô hình này: nhân vật khác dùng chung tên
        # xương (Hips, Spine...) nên không được lấy động tác của họ.
        ten_xuong = {b.name for o in xuong for b in o.data.bones}
        def cua_xuong(a):
            for fc in fcurves_cua(a):
                p = fc.data_path
                if p.startswith('pose.bones["') and p.split('"')[1] in ten_xuong:
                    return True
            return False
        cac = [a for a in act_moi if cua_xuong(a)]
    if not cac:
        return
    chon = next((a for a in cac if a.name == ten_muon or a.name.split("_")[0] == ten_muon), None) if ten_muon else None
    if ten_muon and chon is None:
        CANH_BAO.append(f"{k['ten']}: không có động tác '{ten_muon}', dùng '{cac[0].name}'")
    chon = chon or cac[0]
    dau, cuoi = chon.frame_range
    dai = max(cuoi - dau, 1.0)
    het = bpy.context.scene.frame_end
    for o in xuong:
        ad = o.animation_data_create()
        ad.action = None
        for t in list(ad.nla_tracks):
            ad.nla_tracks.remove(t)
        t = ad.nla_tracks.new()
        st = t.strips.new(chon.name, 1, chon)
        st.action_frame_start = dau
        st.action_frame_end = cuoi
        st.repeat = max(1.0, het / dai)
    DONG_TAC.append(f"{k['ten']}: {chon.name}")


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
    truoc_act = set(bpy.data.actions)
    try:
        bpy.ops.import_scene.gltf(filepath=k["mo_hinh"]["tep"])
    except Exception as e:  # noqa: BLE001 - mọi lỗi nhập đều quay về khối thay thế
        dong = [d.strip() for d in str(e).splitlines() if "Error" in d]
        CANH_BAO.append(f"{k['ten']}: không nhập được mô hình 3D ({dong[-1] if dong else e})")
        return False
    moi = [o for o in bpy.data.objects if o not in truoc]
    act_moi = [a for a in bpy.data.actions if a not in truoc_act]
    # Bỏ vật phụ của bộ nhập (hình dáng xương, nằm trong bộ sưu tập ẩn): không tính vào chiều cao, không render.
    hinh_xuong = {pb.custom_shape for o in moi if o.type == "ARMATURE" for pb in o.pose.bones if pb.custom_shape}
    an = {o for o in moi if o in hinh_xuong or all(c.hide_render for c in o.users_collection)}
    moi = [o for o in moi if o not in an]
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
    chay_dong_tac(k, moi, act_moi)
    if k.get("khau_hinh"):
        mieng_mo_hinh(k, moi)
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
    if k.get("khau_hinh"):
        mieng_khoi(k, goc, cao)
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
    thiet_bi = "CPU"
    if dong_co == "CYCLES":
        scene.cycles.samples = cfg["mau"]
        thiet_bi = chon_thiet_bi(scene, cfg.get("thiet_bi", "CPU"))
        # Khử nhiễu chỉ khi bản Blender có OpenImageDenoise (bản Windows chính thức có; vài bản Linux không).
        scene.cycles.use_denoising = bool(getattr(bpy.app.build_options, "openimagedenoise", False))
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
    return dong_co, thiet_bi


def main():
    canh, ra = doc_tham_so()
    with open(canh, encoding="utf-8") as f:
        kh = json.load(f)
    cfg = kh["khung"]
    ket = []
    for sh in kh["shots"]:
        dong_co, thiet_bi = dung_shot(cfg, sh, ra)
        ket.append({"ma_shot": sh["ma_shot"], "so_khung": sh["so_khung"], "dong_co": dong_co, "thiet_bi": thiet_bi})
    with open(os.path.join(ra, "xong.json"), "w", encoding="utf-8") as f:
        json.dump({"blender": bpy.app.version_string, "shots": ket, "canh_bao": CANH_BAO, "mo_hinh_da_nap": DA_NAP,
                   "khau_hinh_da_gan": KHAU_HINH, "dong_tac_da_chay": DONG_TAC}, f, ensure_ascii=False)


main()
