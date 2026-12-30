import json
from fractions import Fraction
d=json.load(open('results/wire_annex.json'))
for f in d['files']:
    if 'error' in f: continue
    frames=f['frames']; ch=f['channels']
    num,den=f['duration'].split('/')
    dur=Fraction(int(num),int(den))
    raw=frames*ch
    print(f['file'], 'raw channel-frames', raw, 'duration', dur, float(dur))
    for m,b in [('cc8',2),('cc8-running',1),('cc14',4),('cc14-running',3)]:
        rate=Fraction(raw*b,1)/dur
        print('   raw %-13s %10.1f B/s  %6d permille  %s' % (m, float(rate), int(rate*1000/3125), 'FIT' if rate<3125 else 'OVER'))
    rows={}
    for r in f['rows']:
        rows.setdefault(r['band'],{})[r['model']]=r
    for band in ['1/64']:
        for m in ['cc8','cc8-running','cc14','cc14-running']:
            r=rows[band][m]
            print('   band %s %-13s events %6d  reduction %5.2fx' % (band, m, r['events'], raw/ r['events'] if r['events'] else 0))
