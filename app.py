"""Pengelompok foto per orang. Jalan lokal di PC, tidak mengunggah apa pun.
Pindai folder -> beri nama tiap kelompok wajah -> salin atau pindahkan foto ke folder orang.
Setiap salin/pindah dicatat di riwayat, jadi bisa dikembalikan.
"""
import collections
import concurrent.futures as cf
import datetime
import glob
import json
import os
import pickle
import queue
import re
import shutil
import stat
import sys
import threading
import tkinter as tk
from tkinter import filedialog, messagebox

VERSI = "1.3.0"
BEKU = getattr(sys, "frozen", False)          # True saat jalan sebagai .exe hasil installer
if BEKU:
    # aplikasi tanpa jendela konsol: print() dari library tidak boleh gagal
    for _s in ("stdout", "stderr"):
        if getattr(sys, _s) is None:
            setattr(sys, _s, open(os.devnull, "w"))


def _siapkan_cuda():
    # library CUDA dari paket pip (nvidia-*) harus ada di PATH supaya ONNX Runtime GPU jalan
    base = (os.path.join(sys._MEIPASS, "nvidia") if BEKU
            else os.path.join(os.path.dirname(sys.executable), "Lib", "site-packages", "nvidia"))
    # DLL bisa di nvidia/cudnn/bin atau nvidia/cu13/bin/x86_64: ambil semua folder yang berisi .dll
    for d in {os.path.dirname(p) for p in glob.glob(os.path.join(base, "**", "*.dll"), recursive=True)}:
        os.environ["PATH"] = d + os.pathsep + os.environ.get("PATH", "")
        if hasattr(os, "add_dll_directory"):
            try:
                os.add_dll_directory(d)
            except OSError:
                pass


_siapkan_cuda()

import customtkinter as ctk  # noqa: E402
import cv2  # noqa: E402
import numpy as np  # noqa: E402
from PIL import Image, ImageDraw, ImageOps  # noqa: E402

BASE = os.path.dirname(os.path.abspath(__file__))
# versi installer menyimpan data di AppData, karena folder program tidak boleh ditulisi
DATA = os.path.join(os.environ.get("LOCALAPPDATA", BASE), "PengelompokFoto") if BEKU else BASE
os.makedirs(DATA, exist_ok=True)
CACHE = os.path.join(DATA, "cache_wajah.pkl")
RIWAYAT = os.path.join(DATA, "riwayat_salin.json")
ORANG = os.path.join(DATA, "orang.pkl")      # daftar nama, wajah yang sudah dikenal, dan pengaturan
IKON = os.path.join(getattr(sys, "_MEIPASS", BASE), "ikon.ico")
# model wajah insightface (lisensi non-komersial), diunduh sekali saat pertama dipakai
MODEL_DIR = os.path.join(os.path.expanduser("~"), ".insightface", "models", "buffalo_l")
URL_MODEL = "https://github.com/deepinsight/insightface/releases/download/model-zoo/buffalo_l.zip"
FILE_MODEL = ("det_10g.onnx", "w600k_r50.onnx")   # deteksi wajah + pengenal wajah
EXT = (".jpg", ".jpeg", ".png", ".webp")
MIN_SKOR = 0.70            # skor deteksi wajah minimum
MIN_LEBAR = 40             # lebar wajah minimum; foto dibaca setengah ukuran, jadi 40 = 80 asli
AMBANG = 0.45              # kemiripan minimum untuk satu orang yang sama
AMBANG_KENAL = 0.50        # kemiripan minimum untuk mengisi nama otomatis dari wajah yang sudah dikenal
MAKS_CONTOH = 30           # contoh wajah yang diingat per nama
MIN_WAJAH_KELOMPOK = 3     # kelompok kecil di bawah ini tidak ditampilkan
MAKS_CROP = 24             # potongan wajah per kelompok yang dibuat saat memindai
WAJAH_PER_HALAMAN = 60     # wajah per halaman di jendela Lihat wajah
PER_HALAMAN = 40           # kartu orang yang ditampilkan sekaligus

# ---- warna (mengikuti referensi: latar lavender, kartu putih, ungu tua) ----
BG = "#EEF0F8"
KARTU = "#FFFFFF"
UNGU = "#5B21D6"
UNGU_TUA = "#2E0B7A"
UNGU_HOVER = "#4A16B8"
UNGU_MUDA = "#F1EBFF"
UNGU_GARIS = "#E2D8FB"
TEKS = "#1E1B2E"
REDUP = "#8A8798"
HIJAU = "#16A34A"
MERAH = "#E11D48"
PANEL = "#F8F7FC"          # latar kolom di tab Susun folder
KUNING = "#FFC24B"         # ikon folder


def baca(path):
    # IMREAD_REDUCED_COLOR_2: decode JPEG setengah ukuran, jauh lebih cepat untuk foto HP
    data = np.fromfile(path, dtype=np.uint8)
    return cv2.imdecode(data, cv2.IMREAD_REDUCED_COLOR_2)


def potong(img, bbox, ukuran=96):
    x1, y1, x2, y2 = [int(v) for v in bbox]
    pad = int((x2 - x1) * 0.3)
    h, w = img.shape[:2]
    c = img[max(0, y1 - pad):min(h, y2 + pad), max(0, x1 - pad):min(w, x2 + pad)]
    if c.size == 0:
        c = img
    c = cv2.cvtColor(cv2.resize(c, (ukuran, ukuran)), cv2.COLOR_BGR2RGB)
    return Image.fromarray(c)


def bulat(pil, ukuran):
    """Potongan wajah berbentuk lingkaran (seperti foto profil di referensi)."""
    pil = pil.resize((ukuran * 2, ukuran * 2)).convert("RGBA")
    mask = Image.new("L", pil.size, 0)
    ImageDraw.Draw(mask).ellipse((0, 0, pil.size[0] - 1, pil.size[1] - 1), fill=255)
    pil.putalpha(mask)
    return ctk.CTkImage(light_image=pil, size=(ukuran, ukuran))


def ikon_folder(lebar=18):
    """Ikon folder kuning (digambar sekali, dipakai ulang)."""
    k = 4
    w, h = lebar * k, int(lebar * 0.8) * k
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, int(w * 0.45), int(h * 0.45)), radius=2 * k, fill="#F2AE2E")
    d.rounded_rectangle((0, int(h * 0.18), w - 1, h - 1), radius=3 * k, fill=KUNING)
    return ctk.CTkImage(light_image=im, size=(lebar, int(lebar * 0.8)))


def foto_kecil(path, ukuran=112):
    """Thumbnail persegi untuk contoh foto; None kalau foto tidak bisa dibuka."""
    try:
        with Image.open(path) as im:
            im.draft("RGB", (ukuran * 2, ukuran * 2))     # JPEG dibaca kecil, jauh lebih cepat
            return ImageOps.fit(ImageOps.exif_transpose(im).convert("RGB"), (ukuran, ukuran))
    except Exception:
        return None


def model_ada():
    return all(os.path.exists(os.path.join(MODEL_DIR, f)) for f in FILE_MODEL)


def unduh_model(lapor):
    """Unduh dan ekstrak buffalo_l.zip. lapor(sudah, total) dipanggil tiap 1 MB."""
    import urllib.request
    import zipfile
    induk = os.path.dirname(MODEL_DIR)
    os.makedirs(induk, exist_ok=True)
    part = os.path.join(induk, "buffalo_l.zip.part")
    with urllib.request.urlopen(URL_MODEL, timeout=60) as r, open(part, "wb") as f:
        total, sudah = int(r.headers.get("Content-Length") or 0), 0
        while True:
            blok = r.read(1 << 20)
            if not blok:
                break
            f.write(blok)
            sudah += len(blok)
            lapor(sudah, total)
    # ekstrak ke folder sementara dulu, supaya unduhan yang putus tidak meninggalkan model rusak
    baru = MODEL_DIR + ".baru"
    shutil.rmtree(baru, ignore_errors=True)
    with zipfile.ZipFile(part) as z:
        z.extractall(baru)
    shutil.rmtree(MODEL_DIR, ignore_errors=True)
    os.replace(baru, MODEL_DIR)
    os.replace(part, os.path.join(induk, "buffalo_l.zip"))


def muat_model():
    from insightface.app import FaceAnalysis
    # hanya deteksi + pengenal wajah yang dipakai; umur, titik wajah, dan bentuk 3D tidak dimuat
    app = FaceAnalysis(name="buffalo_l", allowed_modules=["detection", "recognition"],
                       providers=["CUDAExecutionProvider", "CPUExecutionProvider"])
    app.prepare(ctx_id=0, det_size=(640, 640))
    return app


def muat_cache():
    if os.path.exists(CACHE):
        try:
            with open(CACHE, "rb") as f:
                return pickle.load(f)
        except Exception:
            return {}
    return {}


def simpan_cache(cache):
    tmp = CACHE + ".tmp"
    with open(tmp, "wb") as f:
        pickle.dump(cache, f)
    os.replace(tmp, CACHE)


def muat_orang():
    data = {"nama": [], "wajah": {}, "susunan": []}
    if os.path.exists(ORANG):
        try:
            with open(ORANG, "rb") as f:
                data.update(pickle.load(f))
        except Exception:
            pass
    rapikan_susunan(data["susunan"])
    return data


def simpan_orang(data):
    tmp = ORANG + ".tmp"
    with open(tmp, "wb") as f:
        pickle.dump(data, f)
    os.replace(tmp, ORANG)


def kenali(centroid, wajah_dikenal):
    """Nama dari wajah yang sudah pernah diberi nama, atau '' kalau tidak ada yang cukup mirip."""
    c = centroid / (np.linalg.norm(centroid) + 1e-9)
    terbaik, skor = "", AMBANG_KENAL
    for nama, contoh in wajah_dikenal.items():
        if len(contoh) == 0:
            continue
        s = float(np.max(contoh @ c))
        if s >= skor:
            terbaik, skor = nama, s
    return terbaik


def peta_susunan(susunan, induk=""):
    """Susunan folder buatan pengguna -> {nama orang: [jalur folder]}.
    Simpul susunan: {"nama": str, "isi": [nama orang], "anak": [simpul]}."""
    peta = {}
    for f in susunan:
        jalur = os.path.join(induk, f["nama"]) if induk else f["nama"]
        for n in f["isi"]:
            peta.setdefault(n, []).append(jalur)
        for n, isi in peta_susunan(f["anak"], jalur).items():
            peta.setdefault(n, []).extend(isi)
    return peta


def folder_untuk(nama, susunan):
    """Folder tujuan (relatif) untuk satu foto, dari kumpulan nama orang di foto itu.
    Hanya folder buatan pengguna; foto masuk sekali per folder walau berisi beberapa orang.
    Orang yang tidak ada di folder mana pun tidak disalin."""
    peta = peta_susunan(susunan)
    return list(dict.fromkeys(j for n in sorted(nama) for j in peta.get(n, [])))


def pecah_per_orang(f):
    """Isi folder f dipindah ke subfolder per orang (nama subfolder = nama orang)."""
    for n in f["isi"]:
        anak = next((a for a in f["anak"] if a["nama"] == n), None)
        if anak is None:
            f["anak"].append({"nama": n, "isi": [n], "anak": []})
        elif n not in anak["isi"]:
            anak["isi"].append(n)
    f["isi"] = []


def rapikan_susunan(susunan):
    """Susunan versi lama: folder 'pisah per orang' jadi subfolder per orang, kunci 'pisah' dibuang."""
    for f in susunan:
        if f.pop("pisah", False):
            pecah_per_orang(f)
        rapikan_susunan(f["anak"])
    return susunan


def susunan_ganti_nama(susunan, lama, baru=None):
    """Ganti (atau hapus kalau baru=None) nama orang di seluruh susunan."""
    for f in susunan:
        if lama in f["isi"]:
            f["isi"] = [x for x in f["isi"] if x != lama]
            if baru and baru not in f["isi"]:
                f["isi"].append(baru)
        susunan_ganti_nama(f["anak"], lama, baru)


def jalur_susunan(susunan, induk=""):
    """Semua folder di susunan (untuk pratinjau), urut seperti susunannya."""
    out = []
    for f in susunan:
        jalur = os.path.join(induk, f["nama"]) if induk else f["nama"]
        out += [jalur] + jalur_susunan(f["anak"], jalur)
    return out


def tujuan_bebas(folder, src):
    """Jalur tujuan untuk src di folder. None kalau foto yang sama (nama + ukuran) sudah ada.
    Foto lain dengan nama file sama diberi nama 'IMG_1 (2).jpg' supaya tidak tertimpa atau terlewat."""
    nama, ext = os.path.splitext(os.path.basename(src))
    ukuran = os.path.getsize(src)
    dst, n = os.path.join(folder, nama + ext), 2
    while os.path.exists(dst):
        if os.path.getsize(dst) == ukuran:
            return None
        dst, n = os.path.join(folder, f"{nama} ({n}){ext}"), n + 1
    return dst


def _berurutan(ex, daftar, fn, jendela=32):
    """Baca (decode) foto di depan sambil hasil sebelumnya diproses, tetap urut."""
    antri = collections.deque()
    for x in daftar:
        antri.append((x, ex.submit(fn, x)))
        if len(antri) >= jendela:
            xx, f = antri.popleft()
            yield xx, f.result()
    while antri:
        xx, f = antri.popleft()
        yield xx, f.result()


def daftar_foto(folder):
    """Semua foto di folder ini sampai folder terdalam -> ([(path, (ukuran, mtime))], jumlah kembar).
    Foto kembar (nama file dan ukuran sama, misalnya salinan di folder tiap orang) dihitung sekali."""
    hasil, kunci, kembar = [], set(), 0
    for dp, dn, fn in os.walk(folder):
        dn.sort()
        for f in sorted(fn):
            if not f.lower().endswith(EXT):
                continue
            p = os.path.join(dp, f)
            try:
                st = os.stat(p)
            except OSError:
                continue
            k = (f.lower(), st.st_size)
            if k in kunci:
                kembar += 1
                continue
            kunci.add(k)
            hasil.append((p, (st.st_size, int(st.st_mtime))))
    return hasil, kembar


def pindai(folder, app, q, cache):
    daftar, kembar = daftar_foto(folder)
    files = [p for p, _ in daftar]

    # hanya foto baru atau yang berubah yang dibaca ulang
    perlu = [(p, sig) for p, sig in daftar if cache.get(p, {}).get("sig") != sig]
    q.put(("info", f"Dibaca: {len(perlu)} foto baru/berubah, {len(files) - len(perlu)} dari cache"
                   + (f", {kembar} foto kembar dihitung sekali." if kembar else ".")))

    def proses(item):
        return baca(item[0])

    with cf.ThreadPoolExecutor(max_workers=4) as ex:
        for n, ((p, sig), img) in enumerate(_berurutan(ex, perlu, proses), 1):
            q.put(("progres", n, len(perlu), os.path.basename(p)))
            if img is None:
                cache[p] = {"sig": sig, "gagal": True, "wajah": []}
                continue
            wajah = app.get(img)
            cache[p] = {
                "sig": sig,
                "gagal": False,
                "wajah": [(tuple(float(v) for v in f.bbox), float(f.det_score),
                           f.normed_embedding.astype(np.float16)) for f in wajah],
            }
            if n % 2000 == 0:
                simpan_cache(cache)
    simpan_cache(cache)

    # kelompokkan wajah dari seluruh cache (termasuk yang sudah dibaca sebelumnya)
    cent = np.zeros((0, 512), np.float32)
    kelompok = []           # {"n": jumlah wajah, "wajah": [(path, bbox)], "crop": [...]}
    foto_kelompok = {}      # path foto -> set indeks kelompok
    tanpa_wajah, tidak_jelas = [], []
    for p in files:
        c = cache.get(p, {})
        if c.get("gagal"):
            tidak_jelas.append(p)
            continue
        recs = c.get("wajah", [])
        if not recs:
            tanpa_wajah.append(p)
            continue
        for bbox, det, emb16 in recs:
            if det < MIN_SKOR or bbox[2] - bbox[0] < MIN_LEBAR:
                tidak_jelas.append(p)
                continue
            emb = emb16.astype(np.float32)
            idx = -1
            if len(kelompok):
                sims = cent @ emb / (np.linalg.norm(cent, axis=1) + 1e-9)
                j = int(np.argmax(sims))
                if sims[j] >= AMBANG:
                    idx = j
            if idx == -1:
                kelompok.append({"n": 0, "wajah": [], "crop": []})
                cent = np.vstack([cent, emb[None]])
                idx = len(kelompok) - 1
            else:
                n = kelompok[idx]["n"]
                cent[idx] = (cent[idx] * n + emb) / (n + 1)
            kelompok[idx]["n"] += 1
            kelompok[idx]["wajah"].append((p, bbox))
            foto_kelompok.setdefault(p, set()).add(idx)
    for i, k in enumerate(kelompok):
        k["cent"] = cent[i].copy()

    # potongan wajah hanya untuk kelompok yang akan ditampilkan
    cache_img = {}
    for i, k in enumerate(kelompok):
        if k["n"] < MIN_WAJAH_KELOMPOK:
            continue
        for p, bbox in k["wajah"][:MAKS_CROP]:
            if p not in cache_img:
                if len(cache_img) > 200:
                    cache_img.clear()
                cache_img[p] = baca(p)
            img = cache_img[p]
            if img is not None:
                k["crop"].append((potong(img, bbox), p))

    q.put(("selesai", folder, kelompok, foto_kelompok, tanpa_wajah, tidak_jelas, len(files)))


def potong_banyak(wajah):
    """[(path, bbox)] -> [(potongan PIL, path)]; foto yang hilang/rusak dilewati."""
    hasil, terakhir = [], (None, None)
    for p, bbox in wajah:
        if terakhir[0] != p:
            try:
                terakhir = (p, baca(p))
            except OSError:
                terakhir = (p, None)
        if terakhir[1] is not None:
            hasil.append((potong(terakhir[1], bbox), p))
    return hasil


def muat_riwayat():
    if os.path.exists(RIWAYAT):
        with open(RIWAYAT, encoding="utf-8") as f:
            return json.load(f)
    return []


def simpan_riwayat(r):
    with open(RIWAYAT, "w", encoding="utf-8") as f:
        json.dump(r, f, ensure_ascii=False, indent=1)


def jalankan(plan, mode):
    """plan: [(foto, [folder tujuan, ...])]. mode 'salin' atau 'pindah'.
    Saat 'pindah', foto asli pindah ke folder pertama dan folder lain mendapat salinannya.
    Setiap langkah dicatat (sumber, tujuan, jenis) di riwayat."""
    batch = {"waktu": datetime.datetime.now().isoformat(timespec="seconds"), "mode": mode, "item": []}
    ok = lewat = 0
    for src, folders in plan:
        if not os.path.exists(src):
            lewat += 1
            continue
        targets = [t for t in (tujuan_bebas(d, src) for d in folders) if t]
        if not targets:
            lewat += 1
            continue
        asal = src
        for n, dst in enumerate(targets):
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            if mode == "pindah" and n == 0:
                shutil.move(src, dst)
                asal = dst
                batch["item"].append([src, dst, "pindah"])
            else:
                shutil.copy2(asal, dst)
                batch["item"].append([src, dst, "salin"])
        ok += 1
    if batch["item"]:
        r = muat_riwayat()
        r.append(batch)
        simpan_riwayat(r)
    return ok, lewat


def kembalikan_terakhir():
    r = muat_riwayat()
    if not r:
        return 0, 0
    batch = r[-1]
    ok = gagal = 0
    sisa = []
    # dibalik: salinan dihapus dulu, baru foto yang dipindah dikembalikan ke tempat asal
    for item in reversed(batch["item"]):
        src, dst = item[0], item[1]
        jenis = item[2] if len(item) > 2 else batch["mode"]  # riwayat lama tidak punya kolom jenis
        try:
            if not os.path.exists(dst):
                raise FileNotFoundError(dst)
            if jenis == "pindah":
                if os.path.exists(src):
                    raise FileExistsError(src)
                os.makedirs(os.path.dirname(src), exist_ok=True)
                shutil.move(dst, src)
            else:
                os.chmod(dst, stat.S_IWRITE | stat.S_IREAD)
                os.remove(dst)
            ok += 1
        except OSError:
            gagal += 1
            sisa.insert(0, item)
    # riwayat hanya dihapus kalau semua berhasil; yang gagal tetap tercatat
    if gagal == 0:
        r.pop()
    else:
        batch["item"] = sisa
    simpan_riwayat(r)
    return ok, gagal


# ---------------- tampilan ----------------
def jendela_baru(root):
    """Jendela tambahan dengan ikon aplikasi (CTkToplevel memasang ikonnya sendiri setelah ~200 ms)."""
    w = ctk.CTkToplevel(root)
    if os.path.exists(IKON):
        w.after(300, lambda: w.iconbitmap(IKON))
    return w


def huruf(ukuran, tebal=False):
    return ctk.CTkFont(family="Segoe UI", size=ukuran, weight="bold" if tebal else "normal")


def tombol(master, teks, perintah, utama=True, **kw):
    if utama:
        return ctk.CTkButton(master, text=teks, command=perintah, fg_color=UNGU, hover_color=UNGU_HOVER,
                             text_color="white", corner_radius=14, height=40, font=huruf(14, True), **kw)
    return ctk.CTkButton(master, text=teks, command=perintah, fg_color=UNGU_MUDA, hover_color=UNGU_GARIS,
                         text_color=UNGU, corner_radius=14, height=40, font=huruf(14, True), **kw)


def kartu(master, **kw):
    kw.setdefault("fg_color", KARTU)
    kw.setdefault("corner_radius", 22)
    return ctk.CTkFrame(master, **kw)


class Aplikasi:
    def __init__(self, root):
        self.root = root
        root.title(f"Pengelompok Foto per Orang {VERSI}")
        root.geometry("1300x760")
        root.minsize(1100, 660)
        root.configure(fg_color=BG)
        self.model = None
        self.q = queue.Queue()
        self.kelompok = []
        self.foto_kelompok = {}
        self.nama = []
        self.otomatis = set()      # indeks kelompok yang namanya diisi otomatis
        self.tampil = []
        self.jumlah_tampil = 0
        self.jumlah_foto = 0
        self.kotak_nama = {}       # indeks kelompok -> combobox di kartu
        self.orang = muat_orang()
        self.folder = tk.StringVar(value="")
        self.base = tk.StringVar(value="")
        self.tujuan_otomatis = ""  # tujuan yang diisi otomatis dari folder pindai
        self.status = tk.StringVar(value="Pilih folder foto, lalu klik Mulai pindai.")
        self.thumb = {}            # path foto -> thumbnail PIL (contoh foto di tab Susun folder)

        root.grid_columnconfigure(1, weight=1)
        root.grid_rowconfigure(0, weight=1)

        # ===== kolom kiri =====
        kiri = ctk.CTkFrame(root, fg_color="transparent", width=400)
        kiri.grid(row=0, column=0, sticky="nsw", padx=(24, 12), pady=(24, 8))

        hero = kartu(kiri, fg_color=UNGU_TUA, corner_radius=26)
        hero.pack(fill="x")
        ctk.CTkLabel(hero, text="Pengelompok Foto", text_color="#C9B8FF", font=huruf(14)).pack(pady=(16, 0))
        self.lbl_angka = ctk.CTkLabel(hero, text="0 foto", text_color="white", font=huruf(34, True))
        self.lbl_angka.pack()
        self.lbl_sub = ctk.CTkLabel(hero, text="Belum ada folder yang dipindai", text_color="#C9B8FF", font=huruf(13))
        self.lbl_sub.pack(pady=(0, 8))
        self.lbl_folder = ctk.CTkLabel(hero, text="", text_color="white", font=huruf(12), wraplength=330)
        self.lbl_folder.pack(padx=20)
        baris = ctk.CTkFrame(hero, fg_color="transparent")
        baris.pack(pady=(8, 16))
        ctk.CTkButton(baris, text="Pilih folder", command=self.pilih_folder, fg_color="#4B23B0", hover_color="#5A2FCC",
                      corner_radius=14, height=40, width=140, font=huruf(14, True)).pack(side="left", padx=5)
        self.btn_pindai = ctk.CTkButton(baris, text="Mulai pindai", command=self.mulai, fg_color="white",
                                        hover_color="#EDE6FF", text_color=UNGU_TUA, corner_radius=14, height=40,
                                        width=140, font=huruf(14, True))
        self.btn_pindai.pack(side="left", padx=5)

        # aksi cepat, seperti baris Top Up / Send / Request di referensi
        aksi = kartu(kiri)
        aksi.pack(fill="x", pady=(12, 0))
        for kol, (ikon, teks, fn) in enumerate([
                ("⧉", "Salin", lambda: self.terapkan("salin")),
                ("➜", "Pindahkan", lambda: self.terapkan("pindah")),
                ("↺", "Kembalikan", self.kembalikan),
                ("▤", "Buka folder", self.buka_tujuan)]):
            aksi.grid_columnconfigure(kol, weight=1)
            ctk.CTkButton(aksi, text=ikon, command=fn, width=46, height=46, corner_radius=16, fg_color=UNGU_MUDA,
                          hover_color=UNGU_GARIS, text_color=UNGU, font=huruf(22, True)).grid(
                row=0, column=kol, pady=(12, 2))
            ctk.CTkLabel(aksi, text=teks, text_color=TEKS, font=huruf(12)).grid(row=1, column=kol, pady=(0, 10))

        # ===== kolom kanan: daftar orang =====
        kanan = kartu(root)
        kanan.grid(row=0, column=1, sticky="nsew", padx=(12, 24), pady=(24, 8))
        kanan.grid_columnconfigure(0, weight=1)
        kanan.grid_rowconfigure(1, weight=1)
        kepala = ctk.CTkFrame(kanan, fg_color="transparent")
        kepala.grid(row=0, column=0, sticky="ew", padx=24, pady=(20, 8))
        self.tab = ctk.CTkSegmentedButton(kepala, values=["1. Beri nama", "2. Susun folder"], command=self.ganti_tab,
                                          height=36, corner_radius=12, font=huruf(14, True), selected_color=UNGU,
                                          selected_hover_color=UNGU_HOVER, unselected_color=UNGU_MUDA,
                                          unselected_hover_color=UNGU_GARIS, text_color=("white", "white"),
                                          fg_color=UNGU_MUDA)
        self.tab.set("1. Beri nama")
        self.tab.pack(side="left")
        # teks tab yang tidak aktif berwarna ungu (CTkSegmentedButton hanya punya satu warna teks)
        self.tab.after(50, self.warnai_tab)
        self.lbl_hitung = ctk.CTkLabel(kepala, text="", text_color=UNGU, font=huruf(13, True), fg_color="transparent",
                                       corner_radius=12, height=30)
        self.lbl_hitung.pack(side="right")
        ctk.CTkButton(kepala, text="Kelola daftar nama", command=self.kelola_nama, height=30, corner_radius=12,
                      fg_color="transparent", hover_color=UNGU_MUDA, text_color=UNGU,
                      font=huruf(13, True)).pack(side="right", padx=(0, 8))
        self.isi = ctk.CTkScrollableFrame(kanan, fg_color="transparent", scrollbar_button_color=UNGU_GARIS,
                                          scrollbar_button_hover_color="#CBB9F7")
        self.isi.grid(row=1, column=0, sticky="nsew", padx=12, pady=(0, 16))
        for k in range(4):
            self.isi.grid_columnconfigure(k, weight=1, uniform="kartu")
        self.kosong()
        self.papan = self.buat_papan(kanan)
        self.simpul_pilih = self.orang["susunan"][0] if self.orang["susunan"] else None
        self.base.trace_add("write", lambda *a: self.tab.get().startswith("2") and self.gambar_hasil())

        # ===== bawah: progres & status =====
        bawah = ctk.CTkFrame(root, fg_color="transparent")
        bawah.grid(row=1, column=0, columnspan=2, sticky="ew", padx=24, pady=(4, 16))
        self.bar = ctk.CTkProgressBar(bawah, height=8, corner_radius=4, progress_color=UNGU, fg_color=UNGU_GARIS)
        self.bar.set(0)
        self.bar.pack(fill="x")
        ctk.CTkLabel(bawah, textvariable=self.status, text_color=TEKS, font=huruf(13)).pack(anchor="w", pady=(6, 0))
        self.lbl_info = ctk.CTkLabel(bawah, text="", text_color=REDUP, font=huruf(12))
        self.lbl_info.pack(anchor="w")

        self.root.after(150, self.cek_antrian)
        # cek pembaruan hanya di versi installer (atau saat dites dengan PF_CEK_UPDATE=1)
        if BEKU or os.environ.get("PF_CEK_UPDATE"):
            # installer pembaruan yang sudah terpasang dihapus (ditunda, menunggu installernya selesai)
            bersih = threading.Timer(30, lambda: shutil.rmtree(FOLDER_UPDATE, ignore_errors=True))
            bersih.daemon = True
            bersih.start()
            threading.Thread(target=lambda: self.q.put(("update", cek_update())), daemon=True).start()

    # ---- pilih folder ----
    def pilih_folder(self):
        d = filedialog.askdirectory(initialdir=self.folder.get() or None)
        if d:
            self.folder.set(d)
            self.lbl_folder.configure(text=d)
            self.sinkron_tujuan(d)

    def sinkron_tujuan(self, folder):
        # tujuan ikut folder yang dipindai, kecuali kamu sudah memilih tujuan lain sendiri
        if not self.base.get().strip() or self.base.get() == self.tujuan_otomatis:
            self.base.set(folder)
            self.tujuan_otomatis = folder

    def pilih_base(self):
        d = filedialog.askdirectory(initialdir=self.base.get() or None)
        if d:
            self.base.set(d)

    def buka_tujuan(self):
        d = self.base.get().strip()
        if d and os.path.isdir(d):
            os.startfile(d)
        else:
            messagebox.showinfo("Folder tujuan", "Pilih folder tujuan dulu.")

    # ---- pindai ----
    def mulai(self):
        folder = self.folder.get().strip()
        if not folder:
            self.pilih_folder()
            folder = self.folder.get().strip()
            if not folder:
                return
        if not os.path.isdir(folder):
            messagebox.showerror("Folder tidak ada", folder)
            return
        self.sinkron_tujuan(folder)
        self.status.set("Memuat model pengenal wajah...")
        self.bar.set(0)
        self.btn_pindai.configure(state="disabled", text="Memindai...")
        threading.Thread(target=self._kerja, args=(folder,), daemon=True).start()

    def _kerja(self, folder):
        try:
            if self.model is None:
                if not model_ada():
                    try:
                        unduh_model(lambda s, t: self.q.put(("unduh", s, t)))
                    except OSError as e:
                        self.q.put(("gagal", "Model wajah belum bisa diunduh. Pastikan laptop tersambung ke "
                                             f"internet, lalu klik Mulai pindai lagi.\n\nDetail: {e}"))
                        return
                self.q.put(("info", "Memuat model wajah..."))
                self.model = muat_model()
                self.q.put(("info", "Pengenal wajah memakai: " + nama_mesin(self.model)))
            pindai(folder, self.model, self.q, muat_cache())
        except Exception as e:
            self.q.put(("gagal", str(e)))

    def cek_antrian(self):
        try:
            while True:
                m = self.q.get_nowait()
                if m[0] == "progres":
                    _, i, total, nama = m
                    self.bar.set(i / max(total, 1))
                    self.status.set(f"Memindai {i}/{total}: {nama}")
                elif m[0] == "unduh":
                    _, s, t = m
                    self.bar.set(s / t if t else 0)
                    self.status.set(f"Mengunduh model wajah (hanya sekali): {s / 1e6:.0f}"
                                    + (f" dari {t / 1e6:.0f} MB" if t else " MB"))
                elif m[0] == "info":
                    self.lbl_info.configure(text=m[1])
                elif m[0] == "selesai":
                    self.btn_pindai.configure(state="normal", text="Mulai pindai")
                    self.tampil_hasil(*m[1:])
                elif m[0] == "thumb":
                    if m[1] is self.simpul_pilih:
                        self.gambar_contoh()
                elif m[0] == "update":
                    if m[1]:
                        JendelaUpdate(self.root, m[1])
                elif m[0] == "gagal":
                    self.btn_pindai.configure(state="normal", text="Mulai pindai")
                    self.status.set("Gagal.")
                    messagebox.showerror("Gagal", m[1])
        except queue.Empty:
            pass
        self.root.after(150, self.cek_antrian)

    # ---- daftar orang ----
    def kosong(self):
        for w in self.isi.winfo_children():
            w.destroy()
        box = ctk.CTkFrame(self.isi, fg_color="transparent")
        box.grid(row=0, column=0, columnspan=4, pady=120)
        ctk.CTkLabel(box, text="☺", text_color=UNGU, font=huruf(54, True), fg_color=UNGU_MUDA, corner_radius=40,
                     width=96, height=96).pack()
        ctk.CTkLabel(box, text="Belum ada wajah", text_color=TEKS, font=huruf(18, True)).pack(pady=(14, 2))
        ctk.CTkLabel(box, text="Pilih folder foto lalu klik Mulai pindai.\nWajah yang mirip akan dikumpulkan jadi satu kartu.",
                     text_color=REDUP, font=huruf(13)).pack()

    def tampil_hasil(self, folder, kelompok, foto_kelompok, tanpa_wajah, tidak_jelas, jumlah_foto):
        self.kelompok = kelompok
        self.foto_kelompok = foto_kelompok
        self.jumlah_foto = jumlah_foto
        self.tampil = [i for i, k in enumerate(kelompok) if k["n"] >= MIN_WAJAH_KELOMPOK]
        self.tampil.sort(key=lambda i: kelompok[i]["n"], reverse=True)
        # isi nama otomatis untuk wajah yang sudah pernah diberi nama
        self.nama = [""] * len(kelompok)
        self.otomatis = set()
        for i in self.tampil:
            n = kenali(kelompok[i]["cent"], self.orang["wajah"])
            if n:
                self.nama[i] = n
                self.otomatis.add(i)
        for w in self.isi.winfo_children():
            w.destroy()
        self.kotak_nama = {}
        self.jumlah_tampil = 0
        if not self.tampil:
            self.kosong()
        else:
            self.tambah_kartu()
        self.bar.set(0)
        self.status.set(f"Selesai. Beri nama tiap kartu, lalu buat foldernya di tab 2. Susun folder."
                        + (f" {len(self.otomatis)} orang dikenali otomatis." if self.otomatis else ""))
        self.lbl_info.configure(
            text=f"Kelompok kecil (< {MIN_WAJAH_KELOMPOK} wajah) disembunyikan: {len(kelompok) - len(self.tampil)}  ·  "
                 f"Tanpa wajah: {len(tanpa_wajah)}  ·  Wajah tidak jelas: {len(tidak_jelas)} (dibiarkan)")
        self.perbarui_angka()

    def tambah_kartu(self):
        b = getattr(self, "btn_lagi", None)
        if b is not None and b.winfo_exists():
            b.destroy()
        akhir = min(len(self.tampil), self.jumlah_tampil + PER_HALAMAN)
        for pos in range(self.jumlah_tampil, akhir):
            self.buat_kartu(pos, self.tampil[pos])
        self.jumlah_tampil = akhir
        sisa = len(self.tampil) - akhir
        if sisa > 0:
            self.btn_lagi = tombol(self.isi, f"Tampilkan {min(sisa, PER_HALAMAN)} kartu lagi ({sisa} tersisa)",
                                   self.tambah_kartu, utama=False)
            self.btn_lagi.grid(row=akhir // 4 + 1, column=0, columnspan=4, pady=12)

    def buat_kartu(self, pos, i):
        k = self.kelompok[i]
        c = ctk.CTkFrame(self.isi, fg_color="#F8F7FC", corner_radius=20, border_width=1, border_color="#ECE8F7")
        c.grid(row=pos // 4, column=pos % 4, padx=8, pady=8, sticky="nsew")
        if k["crop"]:
            ikon = bulat(k["crop"][0][0], 72)
            lb = ctk.CTkLabel(c, image=ikon, text="", cursor="hand2")
            lb.pack(pady=(16, 6))
            lb.bind("<Button-1>", lambda e, i=i: self.lihat(i))
        ctk.CTkLabel(c, text=f"{k['n']} wajah", text_color=REDUP, font=huruf(12)).pack()
        kotak = ctk.CTkComboBox(c, values=self.orang["nama"], height=34, corner_radius=12, border_color=UNGU_GARIS,
                                button_color=UNGU_GARIS, button_hover_color="#CBB9F7", fg_color="white",
                                text_color=TEKS, font=huruf(13, True), dropdown_font=huruf(13),
                                dropdown_fg_color="white", dropdown_hover_color=UNGU_MUDA, dropdown_text_color=TEKS,
                                justify="center", command=lambda v, i=i: self.beri_nama(i, v))
        kotak.set(self.nama[i])
        kotak.pack(fill="x", padx=14, pady=(6, 4))
        # nama baru cukup diketik lalu Enter (atau klik di luar kotak)
        kotak._entry.bind("<Return>", lambda e, i=i, kt=kotak: self.beri_nama(i, kt.get()))
        kotak._entry.bind("<FocusOut>", lambda e, i=i, kt=kotak: self.beri_nama(i, kt.get()))
        self.kotak_nama[i] = kotak
        tanda = ctk.CTkLabel(c, text="dikenali otomatis" if i in self.otomatis else "",
                             text_color=HIJAU, font=huruf(11))
        tanda.pack()
        kotak.tanda = tanda
        ctk.CTkButton(c, text="Lihat wajah", command=lambda i=i: self.lihat(i), height=30, corner_radius=12,
                      fg_color="transparent", hover_color=UNGU_MUDA, text_color=UNGU, font=huruf(12, True)).pack(
            pady=(0, 12))

    def beri_nama(self, i, nilai):
        nilai = " ".join(nilai.split())
        if nilai == self.nama[i]:
            return
        if nilai and any(ch in nilai for ch in '\\/:*?"<>|'):
            messagebox.showwarning("Nama tidak bisa dipakai", 'Nama tidak boleh berisi \\ / : * ? " < > |')
            self.kotak_nama[i].set(self.nama[i])
            return
        self.nama[i] = nilai
        self.otomatis.discard(i)
        kotak = self.kotak_nama.get(i)
        if kotak is not None:
            kotak.tanda.configure(text="")
            if kotak.get() != nilai:
                kotak.set(nilai)
        if nilai and nilai not in self.orang["nama"]:
            self.orang["nama"].append(nilai)
            simpan_orang(self.orang)
            self.segarkan_pilihan()
        self.perbarui_angka()

    def segarkan_pilihan(self):
        for kt in self.kotak_nama.values():
            kt.configure(values=self.orang["nama"])

    def perbarui_angka(self):
        dinamai = {n for n in self.nama if n}
        self.lbl_angka.configure(text=f"{self.jumlah_foto:,} foto".replace(",", "."))
        self.lbl_sub.configure(text=f"{len(self.tampil)} wajah berbeda  ·  {len(dinamai)} orang diberi nama"
                               if self.tampil else "Belum ada folder yang dipindai")
        sudah = sum(1 for i in self.tampil if self.nama[i])
        self.lbl_hitung.configure(text=f"  {sudah}/{len(self.tampil)} kartu diberi nama  " if self.tampil else "",
                                  fg_color=UNGU_MUDA if self.tampil else "transparent")

    # ---- lihat satu kelompok ----
    def lihat(self, i):
        k = self.kelompok[i]
        win = jendela_baru(self.root)
        win.title(f"{self.nama[i] or 'Wajah tanpa nama'} · {k['n']} wajah")
        win.geometry("1180x700")
        win.configure(fg_color=BG)
        win.transient(self.root)
        win.after(100, win.lift)
        win.grid_columnconfigure(1, weight=1)
        win.grid_rowconfigure(0, weight=1)
        kiri = kartu(win)
        kiri.grid(row=0, column=0, sticky="ns", padx=(20, 10), pady=20)
        ctk.CTkLabel(kiri, text="Ini siapa?", text_color=TEKS, font=huruf(18, True)).pack(anchor="w", padx=20, pady=(18, 6))
        kotak = ctk.CTkComboBox(kiri, values=self.orang["nama"], height=38, corner_radius=12, border_color=UNGU_GARIS,
                                button_color=UNGU_GARIS, fg_color="white", text_color=TEKS, font=huruf(14, True),
                                dropdown_fg_color="white", dropdown_hover_color=UNGU_MUDA, dropdown_text_color=TEKS)
        kotak.set(self.nama[i])
        kotak.pack(fill="x", padx=20)

        def simpan_nama(*a):
            self.beri_nama(i, kotak.get())
            win.title(f"{self.nama[i] or 'Wajah tanpa nama'} · {k['n']} wajah")
        kotak.configure(command=lambda v: simpan_nama())
        kotak._entry.bind("<Return>", simpan_nama)
        kotak._entry.bind("<FocusOut>", simpan_nama)
        ctk.CTkLabel(kiri, text="Klik wajah untuk melihat fotonya.", text_color=REDUP, font=huruf(12)).pack(
            anchor="w", padx=20, pady=(10, 0))
        status = ctk.CTkLabel(kiri, text="", text_color=UNGU, font=huruf(12, True))
        status.pack(anchor="w", padx=20, pady=(0, 6))
        grid = ctk.CTkScrollableFrame(kiri, fg_color="transparent", width=470, scrollbar_button_color=UNGU_GARIS)
        grid.pack(fill="both", expand=True, padx=12, pady=(0, 16))
        kanan = kartu(win)
        kanan.grid(row=0, column=1, sticky="nsew", padx=(10, 20), pady=20)
        foto = ctk.CTkLabel(kanan, text="Pratinjau foto muncul di sini", text_color=REDUP, font=huruf(14))
        foto.pack(fill="both", expand=True, padx=16, pady=(16, 4))
        jalur = ctk.CTkLabel(kanan, text="", text_color=REDUP, font=huruf(11), wraplength=620)
        jalur.pack(pady=(0, 14))

        def preview(p):
            try:
                img = baca(p)
            except OSError:
                img = None
            if img is None:
                foto.configure(image=None, text="Foto tidak ditemukan (mungkin sudah dipindah atau dihapus)")
                jalur.configure(text=p)
                return
            h, w = img.shape[:2]
            s = min(620 / w, 560 / h, 1.0)
            pil = Image.fromarray(cv2.cvtColor(img, cv2.COLOR_BGR2RGB))
            foto.configure(image=ctk.CTkImage(light_image=pil, size=(int(w * s), int(h * s))), text="")
            jalur.configure(text=p)

        # wajah ditampilkan bertahap; potongan di luar k["crop"] baru dibuat saat diminta (di thread lain)
        tombol = ctk.CTkButton(kiri, text=f"Tampilkan {WAJAH_PER_HALAMAN} lagi", height=34, corner_radius=12,
                               fg_color=UNGU_MUDA, hover_color="#E4DAFB", text_color=UNGU, font=huruf(12, True))
        hasil = queue.Queue()
        tampil = []
        pos = [min(MAKS_CROP, len(k["wajah"]))]   # wajah yang sudah diproses (k["crop"] = wajah[:MAKS_CROP])

        def tambah(potongan):
            for pil, path in potongan:
                j = len(tampil)
                lb = ctk.CTkLabel(grid, image=ctk.CTkImage(light_image=pil, size=(96, 96)), text="",
                                  cursor="hand2", width=96, height=96)
                lb.grid(row=j // 4, column=j % 4, padx=4, pady=4)
                lb.bind("<Button-1>", lambda e, p=path: preview(p))
                tampil.append(path)
            status.configure(text=f"Menampilkan {len(tampil)} dari {k['n']} wajah")
            if pos[0] < len(k["wajah"]):
                tombol.configure(state="normal", text=f"Tampilkan {min(WAJAH_PER_HALAMAN, len(k['wajah']) - pos[0])} lagi")
                tombol.pack(fill="x", padx=20, pady=(0, 16))
            else:
                tombol.pack_forget()

        def tunggu():
            try:
                tambah(hasil.get_nowait())
            except queue.Empty:
                if win.winfo_exists():
                    win.after(80, tunggu)

        def lagi(jumlah=WAJAH_PER_HALAMAN):
            tombol.configure(state="disabled", text="Memuat wajah...")
            bagian = k["wajah"][pos[0]:pos[0] + jumlah]
            pos[0] += len(bagian)
            threading.Thread(target=lambda: hasil.put(potong_banyak(bagian)), daemon=True).start()
            tunggu()

        tombol.configure(command=lagi)
        tambah(k["crop"])
        if pos[0] < len(k["wajah"]):
            lagi(WAJAH_PER_HALAMAN - pos[0])      # lengkapi halaman pertama
        if k["crop"]:
            preview(k["crop"][0][1])

    # ---- kelola nama ----
    def kelola_nama(self):
        win = jendela_baru(self.root)
        win.title("Daftar nama")
        win.geometry("440x560")
        win.configure(fg_color=BG)
        win.transient(self.root)
        win.after(100, win.lift)
        box = kartu(win)
        box.pack(fill="both", expand=True, padx=18, pady=18)
        ctk.CTkLabel(box, text="Daftar nama", text_color=TEKS, font=huruf(18, True)).pack(anchor="w", padx=20, pady=(18, 2))
        ctk.CTkLabel(box, text="Nama juga dipakai sebagai nama folder.", text_color=REDUP, font=huruf(12)).pack(
            anchor="w", padx=20)
        tambah = ctk.CTkFrame(box, fg_color="transparent")
        tambah.pack(fill="x", padx=20, pady=12)
        baru = ctk.CTkEntry(tambah, placeholder_text="Nama baru, misalnya Budi", height=38, corner_radius=12,
                            border_color=UNGU_GARIS, fg_color="#F7F5FD", text_color=TEKS)
        baru.pack(side="left", fill="x", expand=True)
        daftar = ctk.CTkScrollableFrame(box, fg_color="transparent", scrollbar_button_color=UNGU_GARIS)
        daftar.pack(fill="both", expand=True, padx=12, pady=(0, 16))

        def isi_ulang():
            for w in daftar.winfo_children():
                w.destroy()
            if not self.orang["nama"]:
                ctk.CTkLabel(daftar, text="Belum ada nama. Ketik di atas, atau langsung\nketik nama di kartu wajah.",
                             text_color=REDUP, font=huruf(13)).pack(pady=30)
            for n in self.orang["nama"]:
                b = ctk.CTkFrame(daftar, fg_color="#F8F7FC", corner_radius=14)
                b.pack(fill="x", pady=4, padx=4)
                dikenal = len(self.orang["wajah"].get(n, []))
                ctk.CTkLabel(b, text=n, text_color=TEKS, font=huruf(14, True)).pack(side="left", padx=14, pady=10)
                if dikenal:
                    ctk.CTkLabel(b, text=f"{dikenal} contoh wajah", text_color=REDUP, font=huruf(11)).pack(side="left")
                ctk.CTkButton(b, text="Hapus", width=64, height=30, corner_radius=10, fg_color="transparent",
                              hover_color="#FDE7EC", text_color=MERAH, font=huruf(12, True),
                              command=lambda n=n: hapus(n)).pack(side="right", padx=(0, 8))
                ctk.CTkButton(b, text="Ganti", width=64, height=30, corner_radius=10, fg_color=UNGU_MUDA,
                              hover_color=UNGU_GARIS, text_color=UNGU, font=huruf(12, True),
                              command=lambda n=n: ganti(n)).pack(side="right", padx=4)

        def tambah_nama(*a):
            n = " ".join(baru.get().split())
            if not n or any(ch in n for ch in '\\/:*?"<>|'):
                return
            if n not in self.orang["nama"]:
                self.orang["nama"].append(n)
                simpan_orang(self.orang)
                self.segarkan_pilihan()
            baru.delete(0, "end")
            isi_ulang()

        def ganti(lama):
            d = ctk.CTkInputDialog(text=f"Ganti nama \"{lama}\" menjadi:", title="Ganti nama",
                                   button_fg_color=UNGU, button_hover_color=UNGU_HOVER)
            n = " ".join((d.get_input() or "").split())
            if not n or n == lama or any(ch in n for ch in '\\/:*?"<>|'):
                return
            if n in self.orang["nama"]:
                messagebox.showinfo("Nama sudah ada", f"\"{n}\" sudah ada di daftar.", parent=win)
                return
            self.orang["nama"][self.orang["nama"].index(lama)] = n
            if lama in self.orang["wajah"]:
                self.orang["wajah"][n] = self.orang["wajah"].pop(lama)
            susunan_ganti_nama(self.orang["susunan"], lama, n)
            simpan_orang(self.orang)
            for i, v in enumerate(self.nama):
                if v == lama:
                    self.nama[i] = n
                    if i in self.kotak_nama:
                        self.kotak_nama[i].set(n)
            self.segarkan_pilihan()
            isi_ulang()

        def hapus(n):
            if not messagebox.askyesno("Hapus nama", f"Hapus \"{n}\" dari daftar? Wajah yang diingat untuk nama ini "
                                       f"juga dilupakan. Folder dan foto yang sudah ada tidak dihapus.", parent=win):
                return
            self.orang["nama"].remove(n)
            self.orang["wajah"].pop(n, None)
            susunan_ganti_nama(self.orang["susunan"], n)
            simpan_orang(self.orang)
            for i, v in enumerate(self.nama):
                if v == n:
                    self.nama[i] = ""
                    if i in self.kotak_nama:
                        self.kotak_nama[i].set("")
            self.segarkan_pilihan()
            self.perbarui_angka()
            isi_ulang()

        tombol(tambah, "Tambah", tambah_nama, width=90).pack(side="left", padx=(6, 0))
        baru.bind("<Return>", tambah_nama)
        isi_ulang()

    # ---- tab ----
    def warnai_tab(self):
        for v, b in self.tab._buttons_dict.items():
            b.configure(text_color="white" if v == self.tab.get() else UNGU)

    def ganti_tab(self, v):
        self.warnai_tab()
        if v.startswith("2"):
            self.isi.grid_remove()
            self.papan.grid(row=1, column=0, sticky="nsew", padx=16, pady=(0, 16))
            self.gambar_susunan()
        else:
            self.papan.grid_remove()
            self.isi.grid()

    # ---- susun folder ----
    def buat_papan(self, kanan):
        self.ik_folder = ikon_folder()
        papan = ctk.CTkFrame(kanan, fg_color="transparent")
        papan.grid_rowconfigure(0, weight=1)
        kolom = []
        for k, (judul, sub) in enumerate([("Susunan folder", "Klik folder untuk mengaturnya."),
                                          ("Atur folder", "Perubahan langsung tersimpan."),
                                          ("Hasilnya nanti", "Isi folder tujuan setelah disalin.")]):
            papan.grid_columnconfigure(k, weight=1, uniform="papan")
            box = ctk.CTkFrame(papan, fg_color=PANEL, corner_radius=18)
            box.grid(row=0, column=k, sticky="nsew", padx=6)
            ctk.CTkLabel(box, text=judul, text_color=TEKS, font=huruf(16, True)).pack(anchor="w", padx=16, pady=(14, 0))
            ctk.CTkLabel(box, text=sub, text_color=REDUP, font=huruf(12)).pack(anchor="w", padx=16, pady=(0, 6))
            kolom.append(box)
        self.pohon = ctk.CTkScrollableFrame(kolom[0], fg_color="transparent", scrollbar_button_color=UNGU_GARIS)
        self.pohon.pack(fill="both", expand=True, padx=6, pady=(0, 10))
        self.atur_box = ctk.CTkScrollableFrame(kolom[1], fg_color="transparent", scrollbar_button_color=UNGU_GARIS)
        self.atur_box.pack(fill="both", expand=True, padx=6, pady=(0, 10))

        # folder akar: jalur lengkap, bisa diganti
        akar = ctk.CTkFrame(kolom[2], fg_color=KARTU, corner_radius=14, border_width=1, border_color=UNGU_GARIS)
        akar.pack(fill="x", padx=12, pady=(2, 6))
        ctk.CTkLabel(akar, text="", image=self.ik_folder).pack(side="left", padx=(12, 8), pady=10)
        ctk.CTkButton(akar, text="Ganti", command=self.pilih_base, width=58, height=30, corner_radius=10,
                      fg_color=UNGU_MUDA, hover_color=UNGU_GARIS, text_color=UNGU,
                      font=huruf(12, True)).pack(side="right", padx=10)
        teks = ctk.CTkFrame(akar, fg_color="transparent")
        teks.pack(side="left", fill="x", expand=True, pady=8)
        ctk.CTkLabel(teks, text="Folder tujuan (akar)", text_color=REDUP, font=huruf(11), height=16).pack(anchor="w")
        self.lbl_akar = ctk.CTkLabel(teks, text="", text_color=TEKS, font=huruf(12), wraplength=170, justify="left",
                                     anchor="w")
        self.lbl_akar.pack(anchor="w", fill="x")
        self.hasil_box = ctk.CTkScrollableFrame(kolom[2], fg_color="transparent", scrollbar_button_color=UNGU_GARIS)
        self.hasil_box.pack(fill="both", expand=True, padx=6)
        self.lbl_ringkas = ctk.CTkLabel(kolom[2], text="", text_color=TEKS, font=huruf(12), fg_color=UNGU_MUDA,
                                        corner_radius=12, wraplength=240, justify="left")
        self.lbl_ringkas.pack(fill="x", padx=12, pady=(6, 14), ipady=8)
        return papan

    def simpan_susunan(self):
        simpan_orang(self.orang)

    def induk_simpul(self, f, daftar=None, induk=None):
        """(daftar yang berisi f, simpul induknya)."""
        daftar = self.orang["susunan"] if daftar is None else daftar
        for x in daftar:
            if x is f:
                return daftar, induk
            r = self.induk_simpul(f, x["anak"], x)
            if r:
                return r
        return None

    def jalur_simpul(self, f):
        bagian = []
        while f is not None:
            bagian.insert(0, f["nama"])
            f = self.induk_simpul(f)[1]
        return os.path.join(*bagian)

    def gambar_susunan(self):
        if self.simpul_pilih is not None and not self.induk_simpul(self.simpul_pilih):
            self.simpul_pilih = None
        self.gambar_pohon()
        self.gambar_atur()
        self.gambar_hasil()

    def baris(self, master, dalam):
        """Satu baris pohon folder dengan garis penghubung per tingkat."""
        row = ctk.CTkFrame(master, fg_color="transparent", corner_radius=0, height=1)
        row.pack(fill="x")
        for _ in range(dalam):
            tk.Frame(row, width=2, bg=UNGU_GARIS).pack(side="left", fill="y", padx=(12, 8))
        return row

    def slot(self, master, teks, perintah):
        ctk.CTkButton(master, text=teks, command=perintah, anchor="w", height=32, corner_radius=10, border_width=1,
                      border_color="#D9CFF5", fg_color="transparent", hover_color=UNGU_MUDA, text_color=REDUP,
                      font=huruf(12)).pack(side="left", fill="x", expand=True, pady=3)

    def gambar_pohon(self):
        for w in self.pohon.winfo_children():
            w.destroy()
        if not self.orang["susunan"]:
            ctk.CTkLabel(self.pohon, text="Belum ada folder.\nKlik + Buat folder baru di bawah.\n\nFoto hanya disalin ke "
                                          "folder\nyang kamu buat sendiri.",
                         text_color=REDUP, font=huruf(12)).pack(pady=20)

        def tulis(daftar, dalam):
            for f in daftar:
                pilih = f is self.simpul_pilih
                row = self.baris(self.pohon, dalam)
                ket = f"   ·  {len(f['isi'])} orang" if f["isi"] else ""
                ctk.CTkButton(row, text=f"  {f['nama']}{ket}", image=self.ik_folder, compound="left", anchor="w",
                              height=34, corner_radius=10, border_width=1 if pilih else 0, border_color=UNGU,
                              fg_color=UNGU_MUDA if pilih else "transparent", hover_color=UNGU_MUDA,
                              text_color=TEKS, font=huruf(13, pilih or dalam == 0),
                              command=lambda f=f: self.pilih_simpul(f)).pack(side="left", fill="x", expand=True, pady=1)
                tulis(f["anak"], dalam + 1)
                if pilih:
                    self.slot(self.baris(self.pohon, dalam + 1), f"+   Buat folder di {f['nama']}",
                              lambda f=f: self.tambah_folder(f))
        tulis(self.orang["susunan"], 0)
        self.slot(self.baris(self.pohon, 0), "+   Buat folder baru", lambda: self.tambah_folder(None))

    def pilih_simpul(self, f):
        self.simpul_pilih = f
        self.gambar_pohon()
        self.gambar_atur()
        self.gambar_hasil()

    def foto_per_nama(self):
        hitung = collections.Counter()
        for ids in self.foto_kelompok.values():
            for n in {self.nama[i] for i in ids if self.nama[i]}:
                hitung[n] += 1
        return hitung

    def foto_di_folder(self, jalur):
        """Foto hasil pindai yang akan masuk ke folder ini (folder itu sendiri, bukan subfoldernya)."""
        return [p for p, _ in self.rencana_relatif() if jalur in _]

    def gambar_atur(self):
        box = self.atur_box
        for w in box.winfo_children():
            w.destroy()
        f = self.simpul_pilih
        if f is None:
            ctk.CTkLabel(box, text="Klik sebuah folder di kiri,\natau buat folder baru.", text_color=REDUP,
                         font=huruf(12)).pack(pady=30)
            return
        ctk.CTkLabel(box, text="Nama folder", text_color=TEKS, font=huruf(13, True)).pack(anchor="w", padx=8, pady=(4, 2))
        bar = ctk.CTkFrame(box, fg_color="transparent")
        bar.pack(fill="x", padx=8)
        ctk.CTkButton(bar, text="Hapus", command=lambda: self.hapus_folder(f), width=64, height=36, corner_radius=12,
                      fg_color="transparent", hover_color="#FDE7EC", text_color=MERAH,
                      font=huruf(13, True)).pack(side="right", padx=(6, 0))
        ent = ctk.CTkEntry(bar, height=36, corner_radius=12, border_color=UNGU_GARIS, fg_color="white", text_color=TEKS,
                           font=huruf(14))
        ent.insert(0, f["nama"])
        ent.pack(side="left", fill="x", expand=True)
        ent.bind("<Return>", lambda e: self.ubah_nama_folder(f, ent))
        ent.bind("<FocusOut>", lambda e: self.ubah_nama_folder(f, ent))
        self.ent_folder = ent

        ctk.CTkLabel(box, text="Siapa yang masuk ke sini?", text_color=TEKS, font=huruf(13, True)).pack(
            anchor="w", padx=8, pady=(14, 4))
        if not self.orang["nama"]:
            ctk.CTkLabel(box, text="Belum ada nama. Beri nama wajah\ndulu di tab 1. Beri nama.", text_color=REDUP,
                         font=huruf(12), justify="left").pack(anchor="w", padx=8)
        hitung = self.foto_per_nama()
        for n in self.orang["nama"]:
            v = tk.BooleanVar(value=n in f["isi"])
            ctk.CTkCheckBox(box, text=n + (f"   ·  {hitung[n]} foto" if hitung[n] else ""), variable=v,
                            command=lambda n=n, v=v: self.centang_orang(f, n, v.get()), fg_color=UNGU,
                            hover_color=UNGU_HOVER, border_color="#C9B8F5", checkmark_color="white", text_color=TEKS,
                            font=huruf(13), corner_radius=6).pack(anchor="w", padx=10, pady=2)

        jalur = self.jalur_simpul(f)
        foto = self.foto_di_folder(jalur) if self.foto_kelompok else []
        if not f["isi"]:
            ket = "Belum ada orang di folder ini. Folder ini bisa juga hanya berisi folder lain."
        elif self.foto_kelompok:
            ket = f"{len(foto)} foto masuk ke folder ini. Foto berisi beberapa orang di atas hanya disalin sekali."
        else:
            ket = "Foto berisi beberapa orang di atas hanya disalin sekali ke folder ini."
        ctk.CTkLabel(box, text=ket, text_color=REDUP, font=huruf(12), justify="left", wraplength=230).pack(anchor="w", padx=8, pady=(8, 0))
        if len(f["isi"]) > 1:
            tombol(box, "⚡  Pecah jadi folder per orang", lambda: self.per_orang(f), utama=False).pack(
                fill="x", padx=8, pady=(10, 0))


    def gambar_contoh(self):
        box = self.contoh_box
        if box is None or not box.winfo_exists():
            return
        for w in box.winfo_children():
            w.destroy()
        for k in range(4):
            box.grid_columnconfigure(k, weight=1, uniform="contoh")
        for n, p in enumerate(x for x in self.contoh_foto if self.thumb.get(x)):
            lb = ctk.CTkLabel(box, text="", image=ctk.CTkImage(light_image=self.thumb[p], size=(56, 56)), cursor="hand2")
            lb.grid(row=n // 4, column=n % 4, pady=3)
            lb.bind("<Button-1>", lambda e, p=p: os.startfile(p))

    def gambar_hasil(self):
        box = self.hasil_box
        for w in box.winfo_children():
            w.destroy()
        base = self.base.get().strip()
        self.lbl_akar.configure(text=os.path.join(os.path.normpath(base), "") if base else
                                "Belum dipilih (ikut folder yang dipindai)")
        susunan = self.orang["susunan"]
        ada_hasil = bool(self.foto_kelompok) and any(self.nama)
        peta = peta_susunan(susunan)
        hitung, lama = collections.Counter(), 0
        if ada_hasil:
            for ids in self.foto_kelompok.values():
                nama = {self.nama[i] for i in ids if self.nama[i]}
                hitung.update(folder_untuk(nama, susunan))
                lama += sum(len(peta.get(n, [])) for n in nama)   # kalau tiap orang disalin sendiri-sendiri

        def tulis(daftar, induk, dalam):
            for f in daftar:
                j = os.path.join(induk, f["nama"]) if induk else f["nama"]
                sorot = f is self.simpul_pilih
                isi = ctk.CTkFrame(self.baris(box, dalam), fg_color=UNGU_GARIS if sorot else "transparent",
                                   corner_radius=8)
                isi.pack(side="left", fill="x", expand=True, pady=1)
                ctk.CTkLabel(isi, text=f"  {f['nama']}", image=self.ik_folder, compound="left", text_color=TEKS,
                             font=huruf(13, sorot or dalam == 0), height=26).pack(side="left", padx=8, pady=2)
                if hitung[j]:
                    ctk.CTkLabel(isi, text=f"{hitung[j]} foto", text_color=REDUP, font=huruf(12), height=26).pack(
                        side="right", padx=8)
                tulis(f["anak"], j, dalam + 1)
        tulis(susunan, "", 0)

        semua = [n for n in dict.fromkeys(self.nama) if n] if ada_hasil else self.orang["nama"]
        lepas = [n for n in semua if n not in peta]
        if lepas:
            ctk.CTkLabel(box, text="Tidak disalin (belum masuk folder): " + ", ".join(lepas), text_color="#9A5B00",
                         fg_color="#FFF4E0", corner_radius=10, font=huruf(12), wraplength=230, justify="left",
                         anchor="w").pack(fill="x", padx=4, pady=(10, 0), ipadx=8, ipady=6)
        self.contoh_box = None
        f = self.simpul_pilih
        foto = self.foto_di_folder(self.jalur_simpul(f)) if f is not None and ada_hasil else []
        if foto:
            ctk.CTkLabel(box, text=f"Contoh foto di {f['nama']}", text_color=TEKS, font=huruf(13, True)).pack(
                anchor="w", padx=4, pady=(14, 4))
            self.contoh_box = ctk.CTkFrame(box, fg_color="transparent")
            self.contoh_box.pack(fill="x", padx=4)
            self.contoh_foto = foto[:8]
            belum = [p for p in self.contoh_foto if p not in self.thumb]
            if belum:
                ctk.CTkLabel(self.contoh_box, text="Memuat foto...", text_color=REDUP, font=huruf(12)).pack(anchor="w")

                def muat(f=f, belum=belum):
                    for p in belum:
                        self.thumb[p] = foto_kecil(p)
                    self.q.put(("thumb", f))
                threading.Thread(target=muat, daemon=True).start()
            else:
                self.gambar_contoh()

        if not susunan:
            teks = "Belum ada folder. Foto hanya disalin ke\nfolder yang kamu buat sendiri."
        elif ada_hasil:
            baru = sum(hitung.values())
            teks = f"Akan disalin: {baru} foto ke {len(hitung)} folder"
            if lama > baru:
                teks += f"\nHemat {lama - baru} foto dobel"
        else:
            teks = "Pindai foto dan beri nama dulu untuk\nmelihat jumlah fotonya."
        self.lbl_ringkas.configure(text=teks)

    def tambah_folder(self, induk):
        daftar = induk["anak"] if induk else self.orang["susunan"]
        ada = {x["nama"] for x in daftar}
        nama, n = "Folder baru", 2
        while nama in ada:
            nama, n = f"Folder baru {n}", n + 1
        f = {"nama": nama, "isi": [], "anak": []}
        daftar.append(f)
        self.simpan_susunan()
        self.simpul_pilih = f
        self.gambar_susunan()
        self.ent_folder.focus_set()
        self.ent_folder.select_range(0, "end")

    def per_orang(self, f):
        pecah_per_orang(f)
        self.simpan_susunan()
        self.gambar_susunan()

    def hapus_folder(self, f):
        if not messagebox.askyesno("Hapus folder", f"Hapus \"{f['nama']}\" beserta folder di dalamnya dari susunan?\n"
                                   "Foto dan folder yang sudah ada di komputer tidak ikut terhapus."):
            return
        daftar, induk = self.induk_simpul(f)
        daftar.remove(f)
        self.simpan_susunan()
        self.simpul_pilih = induk or (self.orang["susunan"][0] if self.orang["susunan"] else None)
        self.gambar_susunan()

    def ubah_nama_folder(self, f, ent):
        n = " ".join(ent.get().split()).strip(". ")
        if n == f["nama"]:
            return
        if not n or any(ch in n for ch in '\\/:*?"<>|'):
            ent.delete(0, "end")
            ent.insert(0, f["nama"])
            messagebox.showwarning("Nama folder tidak bisa dipakai", 'Nama folder tidak boleh kosong atau berisi '
                                   '\\ / : * ? " < > |')
            return
        f["nama"] = n
        self.simpan_susunan()
        self.gambar_pohon()
        self.gambar_hasil()

    def centang_orang(self, f, n, on):
        f["isi"] = [x for x in f["isi"] if x != n] + ([n] if on else [])
        self.simpan_susunan()
        self.gambar_pohon()
        self.gambar_hasil()

    # ---- salin / pindah ----
    def rencana_relatif(self, susunan=None):
        """[(foto, [folder relatif])] menurut nama di kartu dan susunan folder."""
        susunan = self.orang["susunan"] if susunan is None else susunan
        out = []
        for path, ids in self.foto_kelompok.items():
            nama = {self.nama[i] for i in ids if self.nama[i]}
            folders = folder_untuk(nama, susunan)
            if folders:
                out.append((path, folders))
        return out

    def rencana(self):
        base = self.base.get()
        return [(p, [os.path.join(base, f) for f in fs]) for p, fs in self.rencana_relatif()]

    def ingat_wajah(self):
        """Simpan wajah kelompok yang sudah diberi nama, supaya pindaian berikutnya mengenalinya."""
        for i, n in enumerate(self.nama):
            if not n:
                continue
            c = self.kelompok[i]["cent"]
            c = (c / (np.linalg.norm(c) + 1e-9)).astype(np.float32)
            lama = self.orang["wajah"].get(n, np.zeros((0, 512), np.float32))
            if len(lama) and float(np.max(lama @ c)) > 0.95:
                continue        # wajah ini sudah diingat
            self.orang["wajah"][n] = np.vstack([lama, c[None]])[-MAKS_CONTOH:]
        simpan_orang(self.orang)

    def terapkan(self, mode):
        if not self.kelompok:
            messagebox.showinfo("Belum ada hasil", "Pindai folder foto dulu.")
            return
        if not self.base.get().strip():
            messagebox.showinfo("Pilih folder tujuan", "Pilih dulu folder tujuan.")
            return
        plan = self.rencana()
        if not plan:
            messagebox.showinfo("Belum ada yang disalin", "Foto hanya disalin ke folder yang kamu buat sendiri.\n\n"
                                "Buka tab 2. Susun folder, buat folder, lalu centang siapa saja yang masuk.")
            return
        salinan = sum(len(f) for _, f in plan)
        aksi = "memindahkan" if mode == "pindah" else "menyalin"
        tambahan = f" (total {salinan} file karena sebagian foto masuk ke beberapa folder)" if salinan > len(plan) else ""
        if not messagebox.askyesno("Konfirmasi",
                                   f"Akan {aksi} {len(plan)} foto{tambahan}. Bisa dikembalikan lewat "
                                   f"'Kembalikan'. Lanjut?"):
            return
        self.ingat_wajah()
        ok, lewat = jalankan(plan, mode)
        self.status.set(f"Selesai: {ok} foto diproses, {lewat} dilewati (sudah ada). "
                        f"Pindai ulang untuk memperbarui daftar.")

    def kembalikan(self):
        r = muat_riwayat()
        if not r:
            messagebox.showinfo("Tidak ada riwayat", "Belum ada salin atau pindah yang bisa dikembalikan.")
            return
        b = r[-1]
        if not messagebox.askyesno("Kembalikan",
                                   f"Kembalikan batch terakhir ({b['waktu']}, {len(b['item'])} file, "
                                   f"mode: {b['mode']})?"):
            return
        ok, gagal = kembalikan_terakhir()
        messagebox.showinfo("Kembalikan", f"Berhasil: {ok}\nGagal: {gagal}")


# ---------------- pembaruan otomatis ----------------
# PF_URL_RILIS hanya untuk tes pembaruan dengan server lokal
URL_RILIS = os.environ.get("PF_URL_RILIS") or "https://api.github.com/repos/EEDTAN/pengelompok-wajah/releases/latest"
FOLDER_UPDATE = os.path.join(os.environ.get("TEMP") or BASE, "PengelompokFoto-update")
VARIAN = "GPU" if os.path.isdir(os.path.join(getattr(sys, "_MEIPASS", ""), "nvidia")) else "CPU"


def angka_versi(v):
    return tuple(int(x) for x in v.lstrip("vV").split(".") if x.isdigit())


def cek_update():
    """Info rilis terbaru kalau lebih baru dari versi ini, selain itu None.
    Tanpa internet, GitHub lambat, atau error apa pun: None, jadi aplikasi jalan seperti biasa."""
    import urllib.request
    try:
        req = urllib.request.Request(URL_RILIS, headers={"User-Agent": "PengelompokFoto",
                                                         "Accept": "application/vnd.github+json"})
        with urllib.request.urlopen(req, timeout=5) as r:
            rilis = json.load(r)
        if angka_versi(rilis["tag_name"]) <= angka_versi(VERSI):
            return None
        aset = next(a for a in rilis["assets"] if a["name"].endswith(f"-{VARIAN}-Setup.exe"))
        return {"versi": rilis["tag_name"].lstrip("vV"), "catatan": rapikan_catatan(rilis.get("body") or ""),
                "url": aset["browser_download_url"], "nama": aset["name"], "ukuran": aset["size"],
                "digest": aset.get("digest") or ""}
    except Exception:
        return None


def rapikan_catatan(teks):
    """Catatan rilis GitHub (markdown) jadi teks biasa yang enak dibaca di pop-up."""
    baris = []
    for b in teks.replace("\r", "").split("\n"):
        s = b.strip()
        if set(s) <= set("|-: ") and "-" in s:      # garis pemisah tabel
            continue
        if s.startswith("|"):
            s = "  ·  ".join(x.strip() for x in s.strip("|").split("|") if x.strip())
        s = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", s)            # [teks](link) -> teks
        s = s.lstrip("#").strip().replace("**", "").replace("`", "")
        if s.startswith("- "):
            s = "•  " + s[2:]
        baris.append(s)
    return "\n".join(baris).strip()


def unduh_update(info, lapor):
    """Unduh installer pembaruan ke folder Temp, cek ukuran (dan SHA-256 kalau ada). Hasil: path installer."""
    import hashlib
    import urllib.request
    os.makedirs(FOLDER_UPDATE, exist_ok=True)
    tujuan = os.path.join(FOLDER_UPDATE, info["nama"])
    h, sudah = hashlib.sha256(), 0
    req = urllib.request.Request(info["url"], headers={"User-Agent": "PengelompokFoto"})
    with urllib.request.urlopen(req, timeout=60) as r, open(tujuan + ".part", "wb") as f:
        while True:
            blok = r.read(1 << 20)
            if not blok:
                break
            f.write(blok)
            h.update(blok)
            sudah += len(blok)
            lapor(sudah, info["ukuran"])
    if sudah != info["ukuran"]:
        raise OSError(f"unduhan tidak lengkap ({sudah} dari {info['ukuran']} byte)")
    if info["digest"].startswith("sha256:") and info["digest"][7:] != h.hexdigest():
        raise OSError("file unduhan rusak (SHA-256 tidak cocok)")
    os.replace(tujuan + ".part", tujuan)
    return tujuan


class JendelaUpdate:
    """Pop-up: ada versi baru, isi pembaruannya, lalu Perbarui sekarang / Nanti."""

    def __init__(self, root, info):
        self.root, self.info = root, info
        self.q = queue.Queue()
        w = self.win = jendela_baru(root)
        w.title("Pembaruan tersedia")
        w.configure(fg_color=BG)
        w.resizable(False, False)
        w.transient(root)
        w.after(150, lambda: (w.lift(), w.focus_force(), w.grab_set()))
        box = kartu(w)
        box.pack(fill="both", expand=True, padx=16, pady=16)
        atas = kartu(box, fg_color=UNGU_TUA, corner_radius=20)
        atas.pack(fill="x", padx=14, pady=(14, 10))
        ctk.CTkLabel(atas, text="Pembaruan tersedia", text_color="#C9B8FF", font=huruf(13)).pack(pady=(14, 0))
        ctk.CTkLabel(atas, text=f"Versi {info['versi']}", text_color="white", font=huruf(28, True)).pack()
        ctk.CTkLabel(atas, text=f"Versi kamu sekarang {VERSI}  ·  unduhan {info['ukuran'] / 1e6:.0f} MB",
                     text_color="#C9B8FF", font=huruf(12)).pack(pady=(0, 14))
        ctk.CTkLabel(box, text="Yang baru", text_color=TEKS, font=huruf(15, True)).pack(anchor="w", padx=20)
        teks = ctk.CTkTextbox(box, width=460, height=220, corner_radius=14, fg_color="#F7F5FD", text_color=TEKS,
                              font=huruf(13), wrap="word", border_width=0,
                              scrollbar_button_color=UNGU_GARIS)
        teks.insert("1.0", info["catatan"] or "Perbaikan dan peningkatan.")
        teks.configure(state="disabled")
        teks.pack(fill="both", padx=16, pady=(4, 8))
        self.status = ctk.CTkLabel(box, text="Nama dan data pindaianmu tetap aman setelah diperbarui.",
                                   text_color=REDUP, font=huruf(12))
        self.status.pack(anchor="w", padx=20)
        self.bar = ctk.CTkProgressBar(box, height=8, progress_color=UNGU, fg_color=UNGU_GARIS)
        self.bar.set(0)
        tombol_baris = ctk.CTkFrame(box, fg_color="transparent")
        tombol_baris.pack(fill="x", padx=16, pady=(10, 16))
        self.btn_nanti = tombol(tombol_baris, "Nanti", w.destroy, utama=False, width=140)
        self.btn_nanti.pack(side="left")
        self.btn_ya = tombol(tombol_baris, "Perbarui sekarang", self.mulai)
        self.btn_ya.pack(side="right", fill="x", expand=True, padx=(10, 0))
        w.bind("<Return>", lambda e: self.mulai())
        w.bind("<Escape>", lambda e: w.destroy())

    def mulai(self):
        if str(self.btn_ya.cget("state")) == "disabled":
            return
        self.btn_ya.configure(state="disabled", text="Mengunduh...")
        self.btn_nanti.configure(state="disabled")
        self.bar.pack(fill="x", padx=20, pady=(6, 0))
        threading.Thread(target=self._unduh, daemon=True).start()
        self._pantau()

    def _unduh(self):
        try:
            self.q.put(("selesai", unduh_update(self.info, lambda s, t: self.q.put(("progres", s, t)))))
        except Exception as e:
            self.q.put(("gagal", str(e)))

    def _pantau(self):
        try:
            while True:
                m = self.q.get_nowait()
                if m[0] == "progres":
                    self.bar.set(m[1] / max(m[2], 1))
                    self.status.configure(text=f"Mengunduh {m[1] / 1e6:.0f} dari {m[2] / 1e6:.0f} MB...")
                elif m[0] == "selesai":
                    import subprocess
                    self.status.configure(text="Memasang pembaruan. Aplikasi akan terbuka lagi sendiri.")
                    self.win.update()
                    # installer berjalan tanpa wizard, lalu membuka aplikasi lagi (lihat installer.iss)
                    subprocess.Popen([m[1], "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
                    self.root.after(300, self.root.destroy)
                    return
                elif m[0] == "gagal":
                    self.btn_ya.configure(state="normal", text="Coba lagi")
                    self.btn_nanti.configure(state="normal")
                    self.status.configure(text="Gagal mengunduh. Cek internet lalu coba lagi.", text_color=MERAH)
                    return
        except queue.Empty:
            pass
        self.win.after(150, self._pantau)


def uji_mandiri(folder, hasil):
    """`app.exe --uji <folder> <hasil.txt>`: pindai tanpa jendela, untuk mengecek hasil build.
    Memakai cache sementara, jadi data pengguna tidak tersentuh."""
    global CACHE
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        CACHE = os.path.join(d, "cache.pkl")
        try:
            if not model_ada():
                unduh_model(lambda s, t: None)
            m = muat_model()
            q = queue.Queue()
            pindai(folder, m, q, {})
            while (x := q.get())[0] != "selesai":
                pass
            teks = f"OK mesin={nama_mesin(m)} foto={x[6]} wajah={sum(k['n'] for k in x[2])}"
        except Exception as e:
            teks = f"GAGAL {type(e).__name__}: {e}"
    with open(hasil, "w", encoding="utf-8") as f:
        f.write(teks)


def nama_mesin(model):
    prov = model.models["detection"].session.get_providers()[0]
    return "kartu grafis NVIDIA (GPU)" if prov == "CUDAExecutionProvider" else "prosesor (CPU)"


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--uji":
        uji_mandiri(sys.argv[2], sys.argv[3])
        sys.exit()
    ctk.set_appearance_mode("light")
    root = ctk.CTk()
    if os.path.exists(IKON):
        root.iconbitmap(IKON)
    Aplikasi(root)
    root.mainloop()
