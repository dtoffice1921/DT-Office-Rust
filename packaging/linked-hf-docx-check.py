"""Independent OOXML checks for per-variant inheritance, unlink, and PAGE."""
from pathlib import Path
import sys
from zipfile import ZipFile
from xml.etree import ElementTree as ET

root = Path(sys.argv[1])
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
P = "{http://schemas.openxmlformats.org/package/2006/relationships}"

for name, separate in (("linked.docx", False), ("unlinked.docx", True)):
    with ZipFile(root / name) as z:
        assert z.testzip() is None
        doc = ET.fromstring(z.read("word/document.xml"))
        sections = doc.findall(".//" + W + "sectPr")
        assert len(sections) == 2
        refs = [{(x.tag.removeprefix(W),x.get(W+"type")): x.get(R+"id")
                 for x in section if x.tag in (W+"headerReference", W+"footerReference")}
                for section in sections]
        assert len(refs[0]) == 4
        assert refs[1].keys() == ({("footerReference","first")} if separate else set())
        rels = {x.get("Id"): x.get("Target") for x in ET.fromstring(z.read("word/_rels/document.xml.rels")) if x.tag == P+"Relationship"}
        effective = dict(refs[0])
        effective.update(refs[1])
        def part(ref, expect, number=False, bold=False):
            xml = ET.fromstring(z.read("word/" + rels[ref]))
            assert "".join(xml.itertext()).startswith(expect), (name, expect)
            assert bool(xml.findall(".//"+W+"fldSimple")) == number
            if bold:
                assert xml.find(".//"+W+"b") is not None
        part(refs[0][("headerReference","default")], "Đầu chung")
        part(effective[("headerReference","first")], "Đầu đầu đã sửa")
        part(refs[0][("footerReference","default")], "Chân chung", True)
        part(refs[0][("footerReference","first")], "Chân đầu chung", True, True)
        part(effective[("footerReference","first")], "Chân đầu riêng" if separate else "Chân đầu chung", not separate, True)
        assert sections[0].find(W+"pgNumType").get(W+"start") == "4"
        assert sections[1].find(W+"pgNumType") is None
        assert all(s.find(W+"titlePg") is not None for s in sections)
        expected_parts = 5 if separate else 4
        assert len([n for n in z.namelist() if n.startswith(("word/header","word/footer"))]) == expected_parts
        assert all("word/"+rels[rid] in z.namelist() for rid in effective.values())
    print(f"{name}: inherited references, distinct parts, text, style and PAGE verified")
