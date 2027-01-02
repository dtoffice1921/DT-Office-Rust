"""Validate section boundaries, unique refs, layouts, restart and continuation."""
import sys
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
W="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R="{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
PR="{http://schemas.openxmlformats.org/package/2006/relationships}"
for name,restart in [("sections.docx",True),("sections-continued.docx",False)]:
    with ZipFile(Path(sys.argv[1])/name) as z:
        doc=ET.fromstring(z.read("word/document.xml"))
        body=doc.find(W+"body")
        sections=body.findall(".//"+W+"sectPr")
        assert len(sections)==2
        assert body.find(W+"p/"+W+"pPr/"+W+"sectPr") is not None
        assert body[-1].tag==W+"sectPr"
        rels={t.get("Id"):t.get("Target") for t in ET.fromstring(z.read("word/_rels/document.xml.rels")).findall(PR+"Relationship")}
        refs=[]
        for i,sec in enumerate(sections):
            assert sec.find(W+"type").get(W+"val")=="nextPage"
            sz=sec.find(W+"pgSz")
            assert (sz.get(W+"w"),sz.get(W+"h"))==[("11906","8391"),("11906","16838")][i]
            assert sec.find(W+"pgMar").get(W+"top")==["1440","720"][i]
            assert (sec.find(W+"titlePg") is not None)==(i==0)
            num=sec.find(W+"pgNumType")
            assert (num.get(W+"start") if num is not None else None)==("5" if i==0 else "7" if restart else None)
            for kind,variant,expected in [
                ("header","default",f"Đầu P{i+1}"),
                ("footer","default",f"Chân P{i+1}"),
                ("header","first","Đầu riêng P1" if i==0 else ""),
                ("footer","first","Chân riêng P1" if i==0 else "")]:
                ref=next(t for t in sec.findall(W+kind+"Reference") if t.get(W+"type")==variant)
                part=rels[ref.get(R+"id")]
                refs.append(part)
                content=ET.fromstring(z.read("word/"+part))
                texts=[t.text or "" for t in content.iter(W+"t")]
                assert (texts[0] if texts else "")==expected
        assert len(refs)==len(set(refs))==8
        assert z.testzip() is None
    print("PASS",name,"two nextPage sections, isolated header/footer refs, layout and page number")
