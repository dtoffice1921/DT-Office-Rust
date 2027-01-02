"""Synthetic Word math fixture, no personal or proprietary material."""
from io import BytesIO
from pathlib import Path
from docx import Document
from docx.oxml import parse_xml
from docx.shared import Cm
from PIL import Image, ImageDraw

M = "http://schemas.openxmlformats.org/officeDocument/2006/math"
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
def r(text):
    return f'<m:r><m:t>{text}</m:t></m:r>'
def script(tag, base, sub="", sup=""):
    return (f'<m:{tag}><m:e>{base}</m:e>'
            + (f'<m:sub>{sub}</m:sub>' if sub else '')
            + (f'<m:sup>{sup}</m:sup>' if sup else '')
            + f'</m:{tag}>')
def frac(a,b):
    return f'<m:f><m:fPr><m:type m:val="bar"/></m:fPr><m:num>{a}</m:num><m:den>{b}</m:den></m:f>'
def sqrt(e):
    return f'<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e>{e}</m:e></m:rad>'
def omml(seq, display=False):
    body=f'<m:oMath>{seq}</m:oMath>'
    if display: body=f'<m:oMathPara><m:oMathParaPr><m:jc m:val="center"/></m:oMathParaPr>{body}</m:oMathPara>'
    return parse_xml(body.replace('>',f' xmlns:m="{M}" xmlns:w="{W}">',1))
def add(p,seq,display=False):
    p._p.append(omml(seq,display))
d=Document()
sec=d.sections[0]
sec.page_width=Cm(18); sec.page_height=Cm(25)
sec.left_margin=sec.right_margin=Cm(1.6)
sec.top_margin=sec.bottom_margin=Cm(2.4)
sec.header_distance=sec.footer_distance=Cm(.5)
d.add_paragraph("CÔNG THỨC WORD TỔNG HỢP")
p=d.add_paragraph()
add(p,script("sSubSup",r("v"),r("0"),r("2"))+r("=")+frac(r("2s"),sqrt(script("sSup",r("t"),sup=r("2")))),True)
p=d.add_paragraph("TRƯỚC ")
add(p,frac(r("α"),r("β")))
p.add_run(" GIỮA ")
im=Image.new("RGB",(80,40),"white")
ImageDraw.Draw(im).rectangle((2,2,77,37),outline="blue",width=3)
b=BytesIO(); im.save(b,format="PNG"); b.seek(0)
p.add_run().add_picture(b,width=Cm(1.2))
add(p,script("sSub",r("F"),sub=r("1")))
p.add_run(" SAU")
p=d.add_table(1,1).cell(0,0).paragraphs[0]
p.add_run("Ô bảng")
add(p,frac(r("1"),r("2")))
p=d.add_paragraph("Ma trận phức tạp")
add(p,'<m:m><m:mr><m:e>'+r("a")+'</m:e><m:e>'+r("b")+'</m:e></m:mr></m:m>')
d.add_paragraph("DÒNG AN TOÀN")
p=sec.header.paragraphs[0]; p.add_run("Đầu trang ");add(p,script("sSup",r("x"),sup=r("2")))
p=sec.footer.paragraphs[0]; p.add_run("Chân trang ");add(p,sqrt(r("g")))
d.save(Path("rust/desktop/tests/data/imported-math.docx"))
