# Длинные перечисления параметров условий из определений xEdit: статистика игрока и участники событий.
#   python3 tools/params.py <папка с tes5.pas> → строки для schema/enums_gen.txt
import re, sys
t = open(sys.argv[1] + '/tes5.pas', encoding='latin1').read()
def pairs(name):
    b = t[t.index(name + ' := wbEnum([], ['):]; b = b[:b.index('])')]
    return [(int(a, 16), n) for a, n in re.findall(r"\$([0-9A-Fa-f]+)\)?, *'([^']*)'", b)]
def names(name):
    b = t[t.index(name + ' := wbEnum(['):]; b = b[:b.index('])')]
    return re.findall(r"'([^']*)'", b)
print('enum MiscStat {')
for v, n in pairs('wbMiscStatEnum'): print(f'  {v} "{n}"')
print('}\nenum EventMember {')
who = pairs('gdEventMemberEnum')
for v, n in who: print(f'  {v} "{n}"')
print('}\nenum EventParam {')
# Одно число: внизу — что спросить, наверху — у кого из участников.
for i, f in enumerate(names('gdEventFunctionEnum')):
    for v, n in who: print(f'  {v << 16 | i} "{f}: {n}"')
print('}')
