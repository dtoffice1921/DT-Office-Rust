"""Check real multi-paragraph UI save independently of Rust."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source = Path(__file__).resolve().parent.parent / "rust/desktop/tests/data/exam-synthetic.docx"
output = Path(sys.argv[1]) / "exam-multi.docx"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
with ZipFile(source) as a, ZipFile(output) as b:
    assert a.namelist() == b.namelist() and a.comment == b.comment
    assert a.testzip() is None and b.testzip() is None
    for name in a.namelist():
        before, after = a.read(name), b.read(name)
        if name != "word/document.xml":
            assert before == after, name
            continue
        # The first four direct body paragraphs of this synthetic fixture
        # precede tables/drawings. Allow only exact spans of paragraphs 2–4.
        def paragraphs(data):
            return list(re.finditer(rb"<w:p(?:\s[^>]*)?>.*?</w:p>", data, re.S))[:4]
        original, edited = paragraphs(before), paragraphs(after)
        assert len(original) == len(edited) == 4
        reconstructed = before
        for i in (3, 2, 1):
            reconstructed = reconstructed[:original[i].start()] + edited[i][0] + reconstructed[original[i].end():]
        assert reconstructed == after, "unselected XML bytes changed"
        root_a, root_b = ET.fromstring(before), ET.fromstring(after)
        pa = root_a.find(W + "body").findall(W + "p")
        pb = root_b.find(W + "body").findall(W + "p")
        assert len(pa) == len(pb)
        def plain(p):
            return "".join(t.text or "" for t in p.iter(W + "t"))
        assert [plain(p) for p in pa] == [plain(p) for p in pb]
        for i, p in enumerate(pb[:4]):
            flags = []
            for r in p.findall(W + "r"):
                underline = r.find(W + "rPr/" + W + "u")
                flags.extend([underline is not None and underline.get(W + "val") != "none"] * len(plain(r)))
            assert flags == [(i == 1 and j >= 4) or i == 2 or (i == 3 and j < 8) for j in range(len(plain(p)))], i
print("Exact unselected XML and every other ZIP member preserved; only selected characters underlined.")
