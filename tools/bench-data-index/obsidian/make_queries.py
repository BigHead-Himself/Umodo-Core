import os, sys
v = sys.argv[1]; q = os.path.join(v, "Q"); os.makedirs(q, exist_ok=True)
def w(name, text):
    with open(os.path.join(q, name), "w", encoding="utf-8", newline="\n") as f: f.write(text)
w("DV t00.md", "```dataview\nTABLE rating, status, due FROM #t00 WHERE rating >= 3 SORT due DESC\n```\n")
w("DV all.md", "```dataview\nTABLE rating, status, due FROM \"Notes\" SORT file.name ASC\n```\n")
w("DV tasks t01.md", "```dataview\nTASK FROM #t01 WHERE !completed AND due <= date(2026-12-01)\n```\n")
COLS = '''const COLUMNS = [
  { id: "Name", value: (r) => r.$link },
  { id: "rating", value: (r) => r.value("rating") },
  { id: "status", value: (r) => r.value("status") },
  { id: "due", value: (r) => r.value("due") },
];
'''
def dc(query, paging, sort):
    s = 'dc.useArray(data, a => a.sort(r => r.value("due"), "desc"))' if sort == "due" else 'dc.useArray(data, a => a.sort(r => r.$name))'
    return ("```datacorejsx\n" + COLS + "return function View() {\n"
            f"  const data = dc.useQuery('{query}');\n  const rows = {s};\n"
            f"  return <dc.Table rows={{rows}} columns={{COLUMNS}} paging={{{paging}}} />;\n}}\n```\n")
w("DC t00.md", dc("@page and #t00 and rating >= 3", "true", "due"))
w("DC all.md", dc('@page and path(\\"Notes\\")'.replace('\\"', '"'), "true", "name"))
w("DC all unpaged.md", dc('@page and path(\\"Notes\\")'.replace('\\"', '"'), "false", "name"))
w("DC tasks t01.md", "```datacorejsx\nreturn function View() {\n  const data = dc.useQuery('@task and $completed = false and childof(@page and #t01)');\n  return <dc.List rows={data} paging={true} />;\n}\n```\n")
BASE = '''filters:
  and:
{filters}
views:
  - type: table
    name: Table
    order:
      - file.name
      - note.rating
      - note.status
      - note.due
    sort:
      - property: {sortp}
        direction: {sortd}
'''
w("Base t00.base", BASE.format(filters='    - file.hasTag("t00")\n    - \'note.rating >= 3\'', sortp="note.due", sortd="DESC"))
w("Base all.base", BASE.format(filters='    - file.inFolder("Notes")', sortp="file.name", sortd="ASC"))
w("Scratch.md", "# Scratch\n\nTyping area.\n")
print(open(os.path.join(q, "DC all.md"), encoding="utf-8").read())
