"""Independent raw XML verification for vertical and rectangular merge/split."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import re,sys

source=Path(__file__).resolve().parent.parent/"rust/desktop/tests/data/ordinary-table.docx"
w="{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
for mode in ("vertical-merged","rectangle-merged","rectangle-split"):
    out=Path(sys.argv[1])/f"{mode}.docx"
    with ZipFile(source) as a,ZipFile(out) as b:
        assert a.namelist()==b.namelist() and a.comment==b.comment
        assert a.testzip() is None and b.testzip() is None
        for name in a.namelist():
            original,edited=a.read(name),b.read(name)
            if name!="word/document.xml":
                assert original==edited,name
                continue
            match=re.search(rb"<w:tbl>.*?</w:tbl>",original,re.S)
            table=match[0]
            rows=re.findall(rb"<w:tr>.*?</w:tr>",table,re.S)
            assert len(rows)==2
            cells=[re.findall(rb"<w:tc>.*?</w:tc>",row,re.S) for row in rows]
            ps=[[re.search(rb"<w:p>.*?</w:p>",c,re.S)[0] for c in r] for r in cells]
            blank0=ps[0][0].replace("Đại lượng".encode(),b"")
            blank1=ps[1][0].replace("Quãng đường".encode(),b"")
            assert cells[0][0].count(ps[0][0])==1 and cells[1][0].count(ps[1][0])==1
            def cell(r,c,width,span,vm,paras):
                raw=cells[r][c]
                raw=re.sub(rb'w:w="\d+"',b'w:w="'+str(width).encode()+b'"',raw,count=1)
                tag=b""
                if span>1:tag+=b'<w:gridSpan w:val="'+str(span).encode()+b'"/>'
                if vm:tag+=b'<w:vMerge w:val="'+vm.encode()+b'"/>'
                raw=raw.replace(b'<w:shd',tag+b'<w:shd',1)
                return raw.replace(ps[r][c],b"".join(paras))
            if mode=="vertical-merged":
                new=[cell(0,0,2592,1,"restart",[ps[0][0],ps[1][0]])+cells[0][1],
                     cell(1,0,2592,1,"continue",[blank1])+cells[1][1]]
                texts=[[["Đại lượng","Quãng đường"],["Đơn vị"]],[[""],["m"]]]
                widths=[[2592,3168],[2592,3168]]
            elif mode=="rectangle-merged":
                new=[cell(0,0,5760,2,"restart",ps[0]+ps[1]),cell(1,0,5760,2,"continue",[blank1])]
                texts=[[["Đại lượng","Đơn vị","Quãng đường","m"]],[[""]]]
                widths=[[5760],[5760]]
            else:
                new=[cell(0,0,2592,1,None,ps[0]+ps[1])+cell(0,0,3168,1,None,[blank0]),
                     cell(1,0,2592,1,None,[blank1])+cell(1,0,3168,1,None,[blank1])]
                texts=[[["Đại lượng","Đơn vị","Quãng đường","m"],[""]],[[""],[""]]]
                widths=[[2592,3168],[2592,3168]]
            expected=table.replace(rows[0],b"<w:tr>"+new[0]+b"</w:tr>",1).replace(rows[1],b"<w:tr>"+new[1]+b"</w:tr>",1)
            assert edited==original[:match.start()]+expected+original[match.end():],mode
            root=ET.fromstring(edited)
            t=root.find(w+"body").findall(w+"tbl")[0]
            assert [int(x.get(w+"w")) for x in t.find(w+"tblGrid").findall(w+"gridCol")]==[2592,3168]
            rr=t.findall(w+"tr")
            assert len(rr)==2
            for i,r in enumerate(rr):
                cc=r.findall(w+"tc")
                assert [int(c.find(w+"tcPr/"+w+"tcW").get(w+"w")) for c in cc]==widths[i]
                assert [["".join(k.text or "" for k in p.iter(w+"t")) for p in c.findall(w+"p")] for c in cc]==texts[i]
    print(f"{mode}: exact selected cells only; each original paragraph retained once, all other ZIP members unchanged.")
