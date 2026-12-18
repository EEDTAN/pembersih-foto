"""Tes cepat aturan folder, salin/pindah, dan kembalikan. Jalankan: python tes.py"""
import os
import tempfile

import numpy as np

import app

with tempfile.TemporaryDirectory() as d:
    app.RIWAYAT = os.path.join(d, "riwayat.json")   # jangan sentuh riwayat asli

    # aturan folder
    assert app.folder_untuk(set(), False, "Bersama") == []
    assert app.folder_untuk({"Sari", "Budi"}, False, "Bersama") == ["Budi", "Sari"]
    assert app.folder_untuk({"Sari", "Budi"}, True, "Bersama") == ["Bersama"]
    assert app.folder_untuk({"Budi"}, True, "Bersama") == ["Budi"]

    # susunan folder: campur = sekali, pisah = per orang, bertingkat, orang lain tetap folder sendiri
    j = os.path.join
    susunan = [{"nama": "Keluarga Besar", "isi": [], "pisah": False, "anak": [
        {"nama": "Keluarga Edo", "isi": ["Edo", "Istri", "Anak"], "pisah": False, "anak": []},
        {"nama": "Kandung", "isi": ["Mama", "Papa"], "pisah": True, "anak": []}]}]
    edo = j("Keluarga Besar", "Keluarga Edo")
    assert app.folder_untuk({"Edo", "Istri", "Anak"}, False, "B", susunan) == [edo]
    assert app.folder_untuk({"Mama", "Papa"}, False, "B", susunan) == [j("Keluarga Besar", "Kandung", "Mama"),
                                                                       j("Keluarga Besar", "Kandung", "Papa")]
    assert app.folder_untuk({"Edo", "Mama", "Budi"}, False, "B", susunan) == [edo, j("Keluarga Besar", "Kandung", "Mama"), "Budi"]
    assert app.folder_untuk({"Edo", "Budi", "Sari"}, True, "B", susunan) == [edo, "B"]
    assert app.jalur_susunan(susunan, ["Edo", "Budi"]) == ["Keluarga Besar", edo, j("Keluarga Besar", "Kandung"),
                                                            j("Keluarga Besar", "Kandung", "Mama"),
                                                            j("Keluarga Besar", "Kandung", "Papa"), "Budi"]
    app.susunan_ganti_nama(susunan, "Edo", "Kak Edo")
    app.susunan_ganti_nama(susunan, "Papa")
    assert susunan[0]["anak"][0]["isi"] == ["Istri", "Anak", "Kak Edo"] and susunan[0]["anak"][1]["isi"] == ["Mama"]

    # dua foto berbeda dengan nama file sama -> keduanya masuk (yang kedua diberi nomor); foto sama dilewati
    for sub, isi in [("x", b"satu"), ("y", b"duaaa")]:
        os.makedirs(j(d, sub))
        open(j(d, sub, "IMG.jpg"), "wb").write(isi)
    gab = j(d, "Gabung")
    assert app.jalankan([(j(d, "x", "IMG.jpg"), [gab]), (j(d, "y", "IMG.jpg"), [gab])], "salin") == (2, 0)
    assert sorted(os.listdir(gab)) == ["IMG (2).jpg", "IMG.jpg"]
    assert app.jalankan([(j(d, "y", "IMG.jpg"), [gab])], "salin") == (0, 1)
    assert app.kembalikan_terakhir() == (2, 0) and os.listdir(gab) == []

    # kenali: wajah mirip dapat nama, wajah lain tidak
    v = np.zeros(512, np.float32); v[0] = 1
    w = np.zeros(512, np.float32); w[1] = 1
    assert app.kenali(v * 3, {"Budi": v[None]}) == "Budi"
    assert app.kenali(w, {"Budi": v[None]}) == ""

    # pindah ke dua folder, lalu kembalikan
    foto = os.path.join(d, "a.jpg")
    open(foto, "wb").write(b"isi")
    tujuan = [os.path.join(d, "Budi"), os.path.join(d, "Sari")]
    assert app.jalankan([(foto, tujuan)], "pindah") == (1, 0)
    assert not os.path.exists(foto)
    assert all(open(os.path.join(t, "a.jpg"), "rb").read() == b"isi" for t in tujuan)
    assert app.jalankan([(foto, tujuan)], "salin") == (0, 1)       # sudah ada -> dilewati
    assert app.kembalikan_terakhir() == (2, 0)
    assert os.path.exists(foto) and not any(os.path.exists(os.path.join(t, "a.jpg")) for t in tujuan)

    # riwayat versi lama ([sumber, tujuan] tanpa jenis) tetap bisa dikembalikan
    os.makedirs(tujuan[0], exist_ok=True)
    os.replace(foto, os.path.join(tujuan[0], "a.jpg"))
    app.simpan_riwayat([{"waktu": "x", "mode": "pindah", "item": [[foto, os.path.join(tujuan[0], "a.jpg")]]}])
    assert app.kembalikan_terakhir() == (1, 0) and os.path.exists(foto)

    # folder utama tanpa foto, foto ada di folder dalam (termasuk folder nama orang); kembaran dihitung sekali
    akar = os.path.join(d, "tgl 23")
    for sub, isi in [(r"Pagi\Kamera", b"1"), (r"Malam\a\b\c", b"22"), ("Budi", b"333"), ("Sari", b"333"),
                     ("Sari", b"4444")]:
        os.makedirs(os.path.join(akar, sub), exist_ok=True)
        open(os.path.join(akar, sub, f"IMG_{len(isi)}.JPG"), "wb").write(isi)
    open(os.path.join(akar, "catatan.txt"), "w").write("bukan foto")
    daftar, kembar = app.daftar_foto(akar)
    nama = [os.path.relpath(p, akar) for p, _ in daftar]
    assert nama == [r"Budi\IMG_3.JPG", r"Malam\a\b\c\IMG_2.JPG", r"Pagi\Kamera\IMG_1.JPG", r"Sari\IMG_4.JPG"], nama
    assert kembar == 1

# pembaruan: perbandingan versi dan catatan rilis jadi teks biasa
assert app.angka_versi("v1.10.0") > app.angka_versi("1.9.3") > app.angka_versi("v1.0")
catatan = app.rapikan_catatan("## Yang baru\n| File | Untuk |\n|---|---|\n| **A.exe** | semua |\n- Fitur `x`, lihat [README](https://x.y)")
assert catatan == "Yang baru\nFile  ·  Untuk\nA.exe  ·  semua\n•  Fitur x, lihat README", catatan

print("Semua tes lulus.")
