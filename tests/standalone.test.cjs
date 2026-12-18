const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const net = require('node:net')
const { once } = require('node:events')
const { spawnSync } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')

test('standalone profiles respect occupied ports and stop only their own servers', async t => {
  const home = fs.mkdtempSync('/tmp/byob-')
  const config = path.join(home, '.byob-stack')
  const workspace = path.join(home, 'BYOB Workspaces', 'demo')
  const repo = path.join(workspace, 'site')
  const cli = process.env.BYOB_BIN || path.resolve('target/release/byob')
  const run = action => spawnSync(cli, ['run', action], {
    cwd: workspace, env: { HOME: home, PATH: process.env.PATH }, encoding: 'utf8', timeout: 10000
  })
  fs.mkdirSync(config)
  fs.mkdirSync(repo, { recursive: true })
  assert.equal(spawnSync('git', ['init', '-q', repo]).status, 0)
  fs.writeFileSync(path.join(workspace, 'byob.json'), JSON.stringify([{ name: 'site', path: repo }]))
  const occupied = net.createServer(c => c.end()).listen(0, '127.0.0.1')
  t.after(() => {
    occupied.close()
    run('stop')
    fs.rmSync(home, { recursive: true, force: true })
  })
  await once(occupied, 'listening')
  const port = occupied.address().port
  const profile = name => ({
    command: [process.execPath, '-e', `require('http').createServer((q,r)=>r.end('${name}')).listen(${port},'127.0.0.1')`],
    port
  })
  fs.writeFileSync(path.join(config, 'services.json'), JSON.stringify({
    [repo]: { dev: profile('dev'), prod: profile('prod') }
  }))
  fs.mkdirSync(path.join(repo, 'sub'))
  fs.symlinkSync(path.join(repo, 'sub'), path.join(workspace, 'sub'))
  fs.writeFileSync(path.join(workspace, 'byob.json'), JSON.stringify([{ name: 'sub', path: path.join(repo, 'sub') }]))
  assert.match(run('dev').stderr, /Expected a checkout root/)
  fs.writeFileSync(path.join(workspace, 'byob.json'), JSON.stringify([{ name: 'site', path: repo }]))
  assert.match(run('dev').stderr, /Port already in use/)
  assert.ok(occupied.listening)
  await new Promise(resolve => occupied.close(resolve))
  for (const action of ['dev', 'prod']) {
    const start = run(action)
    assert.equal(start.status, 0, start.stderr)
    const url = 'http://127.0.0.1:' + port
    for (let i = 0; i < 50 && !run('status').stdout.includes(url); i++) await delay(50)
    assert.ok(run('status').stdout.includes(url))
    assert.equal(await (await fetch(url, { headers: { connection: 'close' } })).text(), action)
    assert.equal(run('stop').status, 0)
    await delay(150)
    await assert.rejects(fetch(url))
  }
})
