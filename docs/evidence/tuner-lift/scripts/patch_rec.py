# patch_rec.py COPY ENTRY INI: write a Car Sound Tuner EngineData ini into the original's engine record ENTRY
# (0x7F0DE0 + 0x4C*ENTRY), as the plugin's copy would hold it. Bank names: the vanilla record whose sound id is
# CarID (its +0x00/+0x04 pointers; the names must be the vanilla CAR_xx names). The GIN name pointer is kept:
# the caller puts the ini's GinsuAccel file under that record's own GIN file name in its copy.
import os, sys, struct, re
sys.path.insert(0, os.environ.get('WINE_TOOLS', '.'))
import peek
s = peek.Session(sys.argv[1]); e = int(sys.argv[2]); ini = {}
for line in open(sys.argv[3]):
    m = re.match(r'\s*([^=\[;]+?)\s*=\s*(.*?)\s*$', line)
    if m: ini[m.group(1).lower()] = m.group(2)
B = 0x7F0DE0; rec = B + 0x4C * e
car = int(ini['carid'])
assert ini['mainrambankname'].upper() == 'CAR_%02d_ENG_MB_EE.ABK' % car
src = B + 0x4C * car
old = s.read(rec, 0x4C)
gin = s.read(s.u32(rec + 0x0C), 40).split(b'\0')[0].decode()
new = struct.pack('<IIIIIIIffiifffffffi',
    s.u32(src), s.u32(src + 4), car, s.u32(rec + 0x0C), int(ini['usedualginsu']), int(ini['ginsudecelid']),
    int(ini['accelfromidleid']), float(ini['maxrpm']), float(ini['minrpm']), int(ini['aemsvol']), int(ini['ginsuaccelvol']),
    float(ini['acceldeltarpmthreshold']), float(ini['aemsmixlrpm']), float(ini['ginsumixlrpm']), float(ini['aemsmixsrpm']),
    float(ini['ginsumixsrpm']), float(ini['unkfloat1']), float(ini['unkfloat2']), int(ini['unk2']))
assert len(new) == 0x4C
s.write(rec, new)
print('entry', e, 'GIN file name kept:', gin)
print('old', old.hex()); print('new', s.read(rec, 0x4C).hex())
print('EE bank', s.read(s.u32(rec), 32).split(b'\0')[0], 'SPU', s.read(s.u32(rec + 4), 32).split(b'\0')[0])
