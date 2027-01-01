"""Check exact ZIP preservation of synthetic XLSX with chart/image/hidden worksheet."""
from pathlib import Path
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import sys
p=Path(sys.argv[1]);ns="{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
assert (p/"undo.xlsx").read_bytes()==(p/"source.xlsx").read_bytes()
with ZipFile(p/"source.xlsx") as a,ZipFile(p/"edited.xlsx") as b:
    assert a.namelist()==b.namelist() and a.comment==b.comment
    assert a.testzip() is None and b.testzip() is None
    assert any(n.startswith("xl/charts/chart") for n in a.namelist())
    assert any(n.startswith("xl/media/") for n in a.namelist())
    target="xl/worksheets/sheet1.xml"
    for n in a.namelist():
        if n!=target: assert a.read(n)==b.read(n),n
    x=ET.fromstring(a.read(target));y=ET.fromstring(b.read(target))
    def cells(root):return {e.attrib["r"]:e for e in root.findall(".//"+ns+"c")}
    old,new=cells(x),cells(y)
    assert new["A1"].find(ns+"v").text=="8" and new["A1"].attrib["s"]==old["A1"].attrib["s"]
    assert new["B1"].find(".//"+ns+"t").text=="Mới & <đẹp>"
    assert new["C1"].find(ns+"v").text=="12" and "C1" not in old
    assert new["A2"].attrib["t"]=="b" and new["A2"].find(ns+"v").text=="0"
    for addr in old:
        if addr not in ["A1","B1","A2"]: assert ET.tostring(old[addr])==ET.tostring(new[addr]),addr
    assert ET.tostring(x.find(ns+"mergeCells"))==ET.tostring(y.find(ns+"mergeCells"))
print("Exact archive entries, styles, chart/image, merged cells, hidden sheet; edited cells correct; undo byte-identical.")
