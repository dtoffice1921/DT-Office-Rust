"""Check genuine body paragraphs, soft break, rich runs, table/header and page seam."""
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import sys
root = Path(sys.argv[1])
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
def contents(p):
    return "".join((e.text or "") if e.tag == W+"t" else "\n" if e.tag == W+"br" else "" for e in p.iter())
for name, expected in [
    ("split.docx", ["ABCDEF", "Tiếng Việt", "Mới\nGHIJKL"]),
    ("joined.docx", ["ABCDEFTiếng ViệtMới\nGHIJKL"]),
]:
    with ZipFile(root/name) as z:
        assert z.testzip() is None
        body=ET.fromstring(z.read("word/document.xml")).find(W+"body")
        paras=body.findall(W+"p")
        assert [contents(p) for p in paras]==expected
        assert len(body.findall(".//"+W+"br"))==1
        assert not any(e.get(W+"type")=="page" for e in body.findall(".//"+W+"br"))
        assert contents(body.find(W+"tbl"))=="Bảng nguyên"
        h=next(n for n in z.namelist() if n.startswith("word/header") and n.endswith(".xml"))
        assert contents(ET.fromstring(z.read(h)))=="Đầu trang nguyên"
        chars=[]
        for p in paras:
            for r in p.findall(W+"r"):
                t=contents(r)
                prop=r.find(W+"rPr")
                style=(prop.find(W+"b") is not None,prop.find(W+"i") is not None,prop.find(W+"u") is not None)
                chars.extend((c,style) for c in t)
        assert "".join(c for c,_ in chars)=="ABCDEFTiếng ViệtMới\nGHIJKL"
        assert all(s==(True,False,False) for _,s in chars[:4])
        assert all(s==(False,True,False) for _,s in chars[4:-4])
        assert all(s==(False,False,True) for _,s in chars[-4:])
print("Body: three real paragraphs, one real soft break, joined into one, styles/table/header intact.")
if len(sys.argv)>2:
    wrapped=Path(sys.argv[2])
    with ZipFile(wrapped/"wrapped_split.docx") as z:
        b=ET.fromstring(z.read("word/document.xml")).find(W+"body")
        p=b.findall(W+"p")
        assert len(p)==2 and all(contents(x) for x in p)
        expected="".join(f"{n:03} Vật lí thực nghiệm á · chuyển động và lực. " for n in range(1,91))
        assert "".join(contents(x) for x in p)==expected
        assert not b.findall(".//"+W+"br")
    print("Page seam: two real paragraphs, original text intact; no fake page breaks.")
