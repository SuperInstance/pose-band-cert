import json
d=json.load(open('results/wire_annex.json'))
models=['cc8','cc8-running','cc14','cc14-running']
for f in d['files']:
    if 'error' in f:
        print(f['file'], 'ERROR', f['error']); continue
    print('')
    print(f['file'], 'frames=%d channels=%d frame_time=%s duration=%s' % (f['frames'], f['channels'], f['frame_time'], f['duration']))
    rows={}
    for r in f['rows']:
        if 'error' in r:
            print('  row error', r); continue
        rows.setdefault(r['band'],{})[r['model']]=(r['events'],r['permille_of_budget'],r['verdict'])
    print('  band    ' + '  '.join('%20s' % m for m in models))
    for band in ['1/64','1/32','1/16','1/8','1/4','1/2','1/1']:
        cells=[]
        for m in models:
            e,p,v=rows[band][m]
            cells.append('%5d pm %-4s %6d ev' % (p, v, e))
        print('  %-6s  ' % band + '  '.join(cells))
