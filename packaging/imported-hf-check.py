"""Independent ZIP/OOXML checks for surgical header/footer operations."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re,sys

folder=Path(sys.argv[1])
fixtures=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data"
M="word/document.xml"; R="word/_rels/document.xml.rels"; T="[Content_Types].xml"
H="word/header1.xml"; NH="word/headerDTSection1.xml"
HR="word/_rels/header1.xml.rels"; NR="word/_rels/headerDTSection1.xml.rels"
W="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
RN="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
w="{"+W+"}"; r="{"+RN+"}"
newref=f'<dtsec0:headerReference xmlns:dtsec0="{W}" xmlns:dtsecr0="{RN}" dtsec0:type="default" dtsecr0:id="rIdDTSection1"/>'.encode()

def read(path):
    with ZipFile(path) as z:
        assert z.testzip() is None
        return z.namelist(),z.comment,{n:z.read(n) for n in z.namelist()}

def same(a,b,changed,added=()):
    order,comment,data=a;order2,comment2,data2=b
    assert comment==comment2 and order2==order+list(added)
    for k,v in data.items():
        if k not in changed:assert v==data2[k],k

def second(raw):
    nodes=list(re.finditer(rb"<w:sectPr(?:\s[^>]*)?>.*?</w:sectPr>",raw,re.S))
    assert len(nodes)==2
    return nodes[1]

def insert(raw):
    node=second(raw)
    where=node.start()+node[0].index(b">")+1
    return raw[:where]+newref+raw[where:]

def relationships(raw):
    node=f'<Relationship Id="rIdDTSection1" Type="{RN}/header" Target="headerDTSection1.xml"/>'.encode()
    assert raw.count(b"</Relationships>")==1
    return raw.replace(b"</Relationships>",node+b"</Relationships>")

def types(raw):
    node=b'<Override PartName="/word/headerDTSection1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>'
    assert raw.count(b"</Types>")==1
    return raw.replace(b"</Types>",node+b"</Types>")

source=read(fixtures/"hf-linked-picture.docx")
dirty=read(folder/"hf-dirty.docx")
same(source,dirty,[H])
assert dirty[2][H]==source[2][H].replace("Đầu trang chung".encode(),"Đầu trang chung đã sửa".encode(),1)
detached=read(folder/"hf-detached.docx")
same(dirty,detached,[M,R,T],(NR,NH))
assert detached[2][M]==insert(dirty[2][M])
assert detached[2][R]==relationships(dirty[2][R])
assert detached[2][T]==types(dirty[2][T])
assert detached[2][NR]==dirty[2][HR]
assert detached[2][NH]==dirty[2][H].replace(b'<wp:docPr id="1"',b'<wp:docPr id="2"',1).replace(b'<pic:cNvPr id="0"',b'<pic:cNvPr id="3"',1)
edited=read(folder/"hf-edited.docx")
same(detached,edited,[NH])
assert edited[2][NH]==detached[2][NH].replace("Đầu trang chung đã sửa".encode(),"Đầu trang riêng B".encode(),1)
print("Image/hyperlink header: only intended new XML/relationship/type entries, identifiers and text; media, original header and rels preserved.")

exam=read(fixtures/"exam-synthetic.docx")
linked=read(folder/"hf-linked.docx")
same(exam,linked,[M])
node=second(exam[2][M])
assert linked[2][M]==exam[2][M][:node.start()]+node[0].replace(b'<w:headerReference w:type="default" r:id="rId11"/>',b'',1)+exam[2][M][node.end():]
separate=read(folder/"hf-exam-separate.docx")
same(linked,separate,[M,R,T],(NH,))
expected=insert(linked[2][M]).replace(b"<w:titlePg/>",f'<w:titlePg xmlns:dtsec0="{W}" dtsec0:val="0"/>'.encode(),1)
assert separate[2][M]==expected
assert separate[2][R]==relationships(linked[2][R])
assert separate[2][T]==types(linked[2][T])
assert separate[2][NH]==linked[2][H].replace("PHỤ LỤC MÔ PHỎNG – PHẦN A".encode(),"PHỤ LỤC MÔ PHỎNG – PHẦN A – RIÊNG B".encode(),1)
sec=ET.fromstring(separate[2][M]).find(w+"body").find(w+"sectPr")
assert sec.find(w+"titlePg").get(w+"val")=="0"
assert sec.findall(w+"headerReference")[0].get(r+"id")=="rIdDTSection1"
assert sec.findall(w+"headerReference")[1].get(r+"id")=="rId12"
assert separate[2]["word/header2.xml"]==exam[2]["word/header2.xml"]
assert separate[2]["word/header3.xml"]==exam[2]["word/header3.xml"]
print("Exam link/unlink: old independent/default/first-page parts retained; only reference/title flag and new header text differ.")
