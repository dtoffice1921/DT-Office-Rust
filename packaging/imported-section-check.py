"""Independent byte-level section geometry verification, synthetic exam only."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re
import sys

source = Path(__file__).resolve().parent.parent / "rust/desktop/tests/data/exam-synthetic.docx"
w = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
for mode in ("section-edited", "section-continued"):
    with ZipFile(source) as a, ZipFile(Path(sys.argv[1]) / f"{mode}.docx") as b:
        assert a.namelist() == b.namelist() and a.comment == b.comment
        assert a.testzip() is None and b.testzip() is None
        for name in a.namelist():
            original, result = a.read(name), b.read(name)
            if name != "word/document.xml":
                assert original == result, name
                continue
            matches = list(re.finditer(rb"<w:sectPr(?:\s[^>]*)?>.*?</w:sectPr>", original, re.S))
            assert len(matches) == 2
            old = matches[1]
            expected = old[0].replace(
                b'<w:pgSz w:w="11906" w:h="16838"/>',
                b'<w:pgSz w:w="16838" w:h="11906" xmlns:dtsec0="http://schemas.openxmlformats.org/wordprocessingml/2006/main" dtsec0:orient="landscape"/>',
            ).replace(
                b'<w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1304"',
                b'<w:pgMar w:top="1000" w:right="1200" w:bottom="1000" w:left="1200"',
            ).replace(
                b'<w:pgNumType w:start="1"/>',
                b'<w:pgNumType w:start="7"/>' if mode == "section-edited" else b'<w:pgNumType />',
            )
            assert result == original[:old.start()] + expected + original[old.end():], mode
            root = ET.fromstring(result)
            sect = root.find(w+"body").find(w+"sectPr")
            size = sect.find(w+"pgSz")
            mar = sect.find(w+"pgMar")
            assert (size.get(w+"w"), size.get(w+"h"), size.get(w+"orient")) == ("16838", "11906", "landscape")
            assert [mar.get(w+n) for n in ("top","right","bottom","left","header","footer","gutter")] == ["1000","1200","1000","1200","720","720","0"]
            assert sect.find(w+"pgNumType").get(w+"start") == ("7" if mode=="section-edited" else None)
            assert len(sect.findall(w+"headerReference")) == len(sect.findall(w+"footerReference")) == 2
            assert sect.find(w+"titlePg") is not None
    print(f"{mode}: exact section attributes only; all other ZIP members unchanged.")
