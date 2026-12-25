#!/usr/bin/env python3
"""A cache for box art from github.com/libretro-thumbnails, so that each picture is downloaded from there only once.
    tools/art-cache.py FOLDER [--listen ADDRESS] [--port 8034]
It listens on this computer only. For the handheld: --listen 0.0.0.0, which lets everyone on your network use it.

Put its address in front of the usual one, without https://, for the lists of names and for the pictures:
    http://localhost:8034/api.github.com/repos/libretro-thumbnails/Nintendo_-_Nintendo_64/git/trees/master:Named_Boxarts
    http://localhost:8034/raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/NAME.png
It fetches nothing else. Lists are fetched again after 30 days. Once there is a list, pictures that are not in it are not
asked for; without one, a missing picture is remembered for 30 days too. Requests to GitHub go out one at a time with a
pause between them, and stop for as long as GitHub says when it has had enough: the answer is 503 then, and an old list is
used if there is one.
http://localhost:8034/ shows what it did. To start afresh, stop it and delete FOLDER."""
import argparse, collections, json, os, re, sys, tempfile, threading, time, urllib.error, urllib.parse, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

KEEP, PAUSE, TIMEOUT = 30 * 86400, 0.25, 20	# seconds
LIST_MAX, PICTURE_MAX = 16 << 20, 8 << 20	# bytes, as in the menus' limits.rs
KIND = r'(Named_(?:Boxarts|Snaps|Titles|Logos))'
LIST = re.compile(r'/api\.github\.com/repos/libretro-thumbnails/([\w-][\w.-]*)/git/trees/master:' + KIND, re.A)
PICTURE = re.compile(r'/raw\.githubusercontent\.com/libretro-thumbnails/([\w-][\w.-]*)/master/' + KIND + r'/([^/\x00-\x1f]{1,250}\.png)', re.A)

class Refused(Exception):
	def __init__(self, status, wait=0): self.status, self.wait = status, wait

class Cache:
	def __init__(self, folder, github=None):
		self.folder, self.github = folder, github	# github: another address instead, for tests
		self.count = collections.Counter()
		self.lock, self.line = threading.Lock(), threading.Lock()
		self.busy, self.names = {}, {}
		self.next = {}	# when each of GitHub's two addresses may be asked again; each has its own limit

	def get(self, path):	# gives the kind of content and the content
		path = urllib.parse.unquote(path, errors='strict')
		found = LIST.fullmatch(path) or PICTURE.fullmatch(path)
		if not found: raise Refused(404)
		place = os.path.join(self.folder, *found.groups())
		with self.lock: one_at_a_time = self.busy.setdefault(place, threading.Lock())
		with one_at_a_time:	# the second who asks for the same thing gets what the first fetched
			if found.re is LIST: return 'application/json', self.list(path, os.path.join(place, '.names.json'))
			return 'image/png', self.picture(path, place)

	def list(self, path, file):
		age = self.age(file)
		if age is not None and age < KEEP: return self.kept(file)
		try:
			data = self.fetch(path, LIST_MAX)
			if not self.read_names(data): raise Refused(502)
		except Refused:
			if age is None: raise
			return self.kept(file)
		self.keep(file, data)
		return data

	def picture(self, path, file):
		if os.path.exists(file): return self.kept(file)
		folder, name = os.path.split(file)
		names, missing = self.known(os.path.join(folder, '.names.json')), os.path.join(folder, '.missing', name)
		age = self.age(missing)
		if (name not in names) if names else (age is not None and age < KEEP):
			self.count['known to be missing'] += 1
			raise Refused(404)
		try: data = self.fetch(path, PICTURE_MAX)
		except Refused as refused:
			if refused.status == 404: self.keep(missing, b'')
			raise
		# A picture, or the name of another one: that is how the collection says that two are the same.
		if not data.startswith(b'\x89PNG\r\n\x1a\n') and not (len(data) < 300 and data.strip().endswith(b'.png')): raise Refused(502)
		self.keep(file, data)
		return data

	def known(self, file):	# the names in a list we have, read once for each version of the file
		try: changed = os.stat(file).st_mtime_ns
		except FileNotFoundError: return None
		if self.names.get(file, (None,))[0] != changed:
			with open(file, 'rb') as list_: self.names[file] = changed, self.read_names(list_.read())
		return self.names[file][1]

	@staticmethod
	def read_names(data):	# None if it is not a whole list
		try:
			answer = json.loads(data)
			return None if answer.get('truncated') else {entry['path'] for entry in answer['tree']}
		except (ValueError, KeyError, TypeError, AttributeError): return None

	@staticmethod
	def age(file):
		try: return time.time() - os.stat(file).st_mtime
		except FileNotFoundError: return None

	def kept(self, file):
		with open(file, 'rb') as kept: data = kept.read()
		self.count['from the cache'] += 1
		return data

	@staticmethod
	def keep(file, data):	# whole or not at all
		os.makedirs(os.path.dirname(file), exist_ok=True)
		handle, new = tempfile.mkstemp(dir=os.path.dirname(file), prefix='.new-')
		with os.fdopen(handle, 'wb') as output: output.write(data)
		os.replace(new, file)

	def fetch(self, path, limit):
		host, rest = path[1:].split('/', 1)
		address = (self.github or 'https://' + host) + '/' + urllib.parse.quote(rest, safe='/:')
		with self.line:
			wait = self.next.get(host, 0) - time.time()
			if wait > 2 * PAUSE: raise Refused(503, wait)
			time.sleep(max(wait, 0))
			self.count['from GitHub'] += 1
			print('fetching', rest, flush=True)
			pause = PAUSE
			try:
				with urllib.request.urlopen(urllib.request.Request(address, headers={'User-Agent': 'box-art-cache'}), timeout=TIMEOUT) as answer:
					data = answer.read(limit + 1)
					length = answer.headers['Content-Length'] or ''
				if len(data) <= limit and length.isdigit() and len(data) != int(length): raise OSError('it stopped halfway')
			except urllib.error.HTTPError as error:
				if error.code == 404: raise Refused(404) from None
				if error.code in (403, 429):
					pause = self.rest(error.headers)
					print(f'GitHub wants a rest of {pause:.0f} s', flush=True)
					raise Refused(503, pause) from None
				raise Refused(502) from None
			except (OSError, urllib.error.URLError) as error:
				print('no answer from GitHub:', error, flush=True)
				pause = 5
				raise Refused(503, pause) from None
			finally: self.next[host] = time.time() + pause
		if len(data) > limit: raise Refused(502)
		return data

	@staticmethod
	def rest(headers):
		number = lambda name: int(headers[name]) if (headers[name] or '').isdigit() else None
		if number('Retry-After') is not None: seconds = number('Retry-After')
		elif headers['X-RateLimit-Remaining'] == '0' and number('X-RateLimit-Reset'): seconds = number('X-RateLimit-Reset') - time.time() + 1
		else: seconds = 60
		return min(max(seconds, 1), 3600)

def handler(cache):
	class Handler(BaseHTTPRequestHandler):
		timeout = 30
		def do_GET(self):
			if self.path == '/':
				return self.answer(200, 'text/plain; charset=utf-8', ''.join(f'{what}: {n}\n' for what, n in sorted(cache.count.items())).encode())
			try: self.answer(200, *cache.get(self.path))
			except Refused as refused: self.answer(refused.status, 'text/plain', b'', refused.wait)
			except UnicodeDecodeError: self.answer(400, 'text/plain', b'')
			except OSError as error:
				print('cannot use the cache:', error, file=sys.stderr, flush=True)
				self.answer(500, 'text/plain', b'')

		def answer(self, status, kind, data, wait=0):
			try:
				self.send_response(status)
				self.send_header('Content-Type', kind)
				self.send_header('Content-Length', str(len(data)))
				if wait: self.send_header('Retry-After', str(int(wait) + 1))
				self.end_headers()
				self.wfile.write(data)
			except (BrokenPipeError, ConnectionResetError): pass

		def log_message(self, *_): pass
	return Handler

def main():
	parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
	parser.add_argument('folder')
	parser.add_argument('--listen', default='127.0.0.1')
	parser.add_argument('--port', type=int, default=8034)
	options = parser.parse_args()
	os.makedirs(options.folder, exist_ok=True)
	server = ThreadingHTTPServer((options.listen, options.port), handler(Cache(options.folder)))
	print(f'box art cache on http://{options.listen}:{options.port}/', flush=True)
	try: server.serve_forever()
	except KeyboardInterrupt: pass

if __name__ == '__main__': main()
