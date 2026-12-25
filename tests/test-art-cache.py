#!/usr/bin/env python3
"""Check tools/art-cache.py against a stand-in for GitHub. Exit 0 if all pass. Needs no network."""
import importlib.util, json, os, tempfile, threading, time, urllib.error, urllib.parse, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

spec = importlib.util.spec_from_file_location('art_cache', os.path.join(os.path.dirname(os.path.abspath(__file__)), '../tools/art-cache.py'))
art_cache = importlib.util.module_from_spec(spec)
spec.loader.exec_module(art_cache)
art_cache.PAUSE = 0.02

PNG = b'\x89PNG\r\n\x1a\n' + b'picture' * 100
NAMES = ["Mario & Luigi's (USA).png", 'Same.png', 'Broken.png', 'Short.png', 'Later.png']
TREE = json.dumps({'tree': [{'path': name} for name in NAMES], 'truncated': False}).encode()
asked, mood = [], {}

class GitHub(BaseHTTPRequestHandler):
	def do_GET(self):
		path = urllib.parse.unquote(self.path)
		asked.append(path)
		time.sleep(mood.get('slow', 0))
		name, status, extra = path.rsplit('/', 1)[1], 200, {}
		data = {'master:Named_Boxarts': TREE, 'Same.png': b"Mario & Luigi's (USA).png", 'Broken.png': b'<html>oops</html>'}.get(name, PNG)
		if 'status' in mood: status, extra, data = mood['status'], mood.get('headers', {}), b''
		elif name.startswith('No'): status, data = 404, b''
		self.send_response(status)
		for key, value in extra.items(): self.send_header(key, value)
		self.send_header('Content-Length', str(len(data) + (50 if name == 'Short.png' else 0)))
		self.end_headers()
		self.wfile.write(data)
	def log_message(self, *_): pass

def serve(handler):
	server = ThreadingHTTPServer(('127.0.0.1', 0), handler)
	threading.Thread(target=server.serve_forever, daemon=True).start()
	return f'http://127.0.0.1:{server.server_port}'

folder = tempfile.TemporaryDirectory()
cache = art_cache.Cache(folder.name, serve(GitHub))
own = serve(art_cache.handler(cache))
LIST = '/api.github.com/repos/libretro-thumbnails/%s/git/trees/master:Named_Boxarts'
def picture(name, console='NES'): return f'/raw.githubusercontent.com/libretro-thumbnails/{console}/master/Named_Boxarts/' + urllib.parse.quote(name)
def get(path):	# status, content, requests that reached GitHub
	before = len(asked)
	try:
		with urllib.request.urlopen(own + path, timeout=10) as answer: status, data = answer.status, answer.read()
	except urllib.error.HTTPError as error: status, data = error.code, error.headers['Retry-After']
	return status, data, len(asked) - before
def rested(): cache.next.clear(); mood.clear()

bad = 0
def check(what, ok):
	global bad
	bad += not ok
	print('ok  ' if ok else 'BAD ', what)

check('a picture is fetched', get(picture(NAMES[0])) == (200, PNG, 1))
check('and then comes from the cache', get(picture(NAMES[0])) == (200, PNG, 0))
check('a missing one gives 404', get(picture('None.png'))[::2] == (404, 1))
check('and is remembered', get(picture('None.png'))[::2] == (404, 0))
check('a list is fetched once', [get(LIST % 'NES'), get(LIST % 'NES')] == [(200, TREE, 1), (200, TREE, 0)])
check('what is not in the list is not asked for', get(picture('Other.png'))[::2] == (404, 0))
check('a picture that is the name of another passes', get(picture('Same.png')) == (200, NAMES[0].encode(), 1))
check('something else instead of a picture is not kept', [get(picture('Broken.png'))[::2] for _ in range(2)] == [(502, 1)] * 2)
check('half a picture is not kept', get(picture('Short.png'))[::2] == (503, 1) and not os.path.exists(folder.name + '/NES/Named_Boxarts/Short.png'))
rested()
for path in ('/', '/example.com/x.png'): status = get(path)[::2]
check('other places are refused', status == (404, 0))
sneaky = ['/raw.githubusercontent.com/libretro-thumbnails/../master/Named_Boxarts/a.png', '/raw.githubusercontent.com/someone/NES/master/Named_Boxarts/a.png',
	picture('a.png').replace('Named_Boxarts/', 'Named_Boxarts/..%2F..%2F'), picture('a.png') + '?x', picture('a.txt'), '/api.github.com/user']
check('so are tricks with paths', all(get(path)[::2] == (404, 0) for path in sneaky))

mood['slow'], results = 0.3, []
threads = [threading.Thread(target=lambda: results.append(get(picture('Later.png'))[:2])) for _ in range(8)]
before = len(asked)
for thread in threads: thread.start()
for thread in threads: thread.join()
check('eight who want the same cause one request', results == [(200, PNG)] * 8 and len(asked) == before + 1)

rested(); mood.update(status=429, headers={'Retry-After': '30'})
status, wait, count = get(picture('New.png', 'SNES'))
check('when GitHub has had enough, the answer is 503 and how long', (status, count) == (503, 1) and 25 <= int(wait) <= 32)
check('and GitHub is left alone', get(picture('New2.png', 'SNES'))[::2] == (503, 0))
check('what is in the cache still works', get(picture(NAMES[0])) == (200, PNG, 0))
file = folder.name + '/NES/Named_Boxarts/.names.json'
os.utime(file, (0, 0))
check('also an old list, after GitHub refused once', [get(LIST % 'NES'), get(LIST % 'NES')] == [(200, TREE, 1), (200, TREE, 0)])
rested(); mood.update(status=403, headers={'X-RateLimit-Remaining': '0', 'X-RateLimit-Reset': str(int(time.time()) + 100)})
check('it understands the other way GitHub says so', 95 <= int(get(LIST % 'SNES')[1]) <= 105)
mood.clear()
check('a rest for lists does not stop pictures', get(picture('New3.png', 'SNES')) == (200, PNG, 1))
rested()
check('an old list is fetched again', get(LIST % 'NES') == (200, TREE, 1))
check('nothing half done is left behind', not [name for _, _, names in os.walk(folder.name) for name in names if name.startswith('.new-')])
raise SystemExit(bad != 0)
