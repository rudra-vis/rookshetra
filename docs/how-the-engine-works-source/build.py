import base64,os,re
os.chdir(os.path.dirname(os.path.abspath(__file__)))
r=lambda f:open(f).read()
css=r('style.css').replace('@@FONT@@',base64.b64encode(open('font.woff2','rb').read()).decode())
icon="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'%3E%3Cpath fill='%23f5f1ea' d='M0 0h4v4H0z'/%3E%3Cpath fill='%23383431' d='M2 0h2v2H2zM0 2h2v2H0z'/%3E%3C/svg%3E"
h=f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Rookshetra: how the engine picks its move</title>
<meta name="description" content="How the Rookshetra engine works: every formula, step by step, with three positions you can try.">
<link rel="icon" href="{icon}">
<style>
{css}</style>
</head>
<body>
{r('pieces.txt')}

{r('body.html')}
<script type="application/json" id="data">{r('data.json')}</script>
<script>
{r('page.js')}</script>
</body>
</html>
'''
open('../how-the-engine-works.html','w').write(h)
bad=set(re.findall(r'[^\x00-\x7f]',re.sub(r'base64,[A-Za-z0-9+/=]+','',h)))-set('×÷−½²“”’·–…')
print(len(h)//1024,'KB; letters outside the font:',bad)
