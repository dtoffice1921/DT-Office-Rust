"""Optional independent rendering comparison, NOT the Rust layout engine.
Requires LibreOffice, Poppler and Pillow. Run after the exam smoke test:
python packaging/exam-layout-check.py <DT_EXAM_SMOKE_DIR>
"""
from pathlib import Path
from tempfile import TemporaryDirectory
from subprocess import run, check_output
from shutil import which
from PIL import Image, ImageChops
import os
import sys

inputs=Path(sys.argv[1]).resolve()
soffice=which("soffice") or which("libreoffice")
assert soffice, "LibreOffice is required"
with TemporaryDirectory(prefix="dt-exam-layout-") as tmp:
    out=Path(tmp)
    env={**os.environ,"XDG_CACHE_HOME":str(out/"cache")}
    run([soffice,f"-env:UserInstallation={(out/'profile').as_uri()}","--headless",
         "--convert-to","pdf","--outdir",str(out),str(inputs/"exam-source.docx"),
         str(inputs/"exam-edited.docx")],check=True,env=env)
    texts={}
    for name in ("exam-source","exam-edited"):
        pdf=out/(name+".pdf")
        info=check_output(["pdfinfo",str(pdf)],text=True)
        assert any(x.split() == ["Pages:","3"] for x in info.splitlines()),info
        texts[name]=check_output(["pdftotext","-layout",str(pdf),"-"],text=True)
        run(["pdftoppm","-r","72","-png",str(pdf),str(out/name)],check=True)
    expected=texts["exam-source"].replace("DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN","DÒNG THÂN BÀI SAU HỘP: ĐÃ CHỈNH SỬA").replace("PHẦN B – ĐẦU TRANG ĐẦU RIÊNG","PHẦN B – ĐẦU TRANG ĐẦU ĐÃ SỬA")
    assert expected==texts["exam-edited"]
    for i in range(1,4):
        a=Image.open(out/f"exam-source-{i}.png").convert("RGB")
        b=Image.open(out/f"exam-edited-{i}.png").convert("RGB")
        assert a.size==b.size
        bbox=ImageChops.difference(a,b).getbbox()
        assert (i==1)==(bbox is None)
        print("Page",i,"changed pixel region:",bbox)
    print("Independent LibreOffice render: 3 pages in both files, text changes only in the two edited lines; page 1 pixel-identical. Word compatibility remains unverified.")
