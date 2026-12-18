// Embedded by stack.rs. The working directory is the user's private config directory.
const fs = require('node:fs')
const path = require('node:path')
const net = require('node:net')
const http = require('node:http')
const { spawn, execFileSync } = require('node:child_process')
const { once } = require('node:events')

process.umask(0o077)
const socket = path.resolve('runner.sock')
const endpoint = 'standalone-endpoint'
const read = file => JSON.parse(fs.readFileSync(file, 'utf8'))
const stacks = new Map()
const host = '127.0.0.1'

function gitDir(cwd) {
  const [root, common] = execFileSync('git', [
    'rev-parse', '--path-format=absolute', '--show-toplevel', '--git-common-dir'
  ], { cwd, encoding: 'utf8' }).trimEnd().split('\n')
  if (fs.realpathSync(cwd) !== fs.realpathSync(root)) throw Error('Expected a checkout root')
  return fs.realpathSync(common)
}

function plan(workspace, profile) {
  const root = fs.realpathSync(path.join(process.env.HOME, 'BYOB Workspaces'))
  if (path.dirname(fs.realpathSync(workspace)) !== root) throw Error('Choose a BYOB workspace')
  if (!fs.existsSync('services.json')) throw Error('Configure ~/.byob-stack/services.json first.')
  const services = new Map(Object.entries(read('services.json')).map(([dir, profiles]) =>
    [gitDir(dir), profiles]))
  const jobs = []
  const ports = new Set()
  for (const { name, path: cwd } of read(path.join(workspace, 'byob.json'))) {
    if (!name || path.basename(name) !== name || name === '.' || name === '..' ||
        !path.isAbsolute(cwd) || fs.realpathSync(path.join(workspace, name)) !== fs.realpathSync(cwd)) {
      throw Error('Invalid workspace entry')
    }
    const profiles = services.get(gitDir(cwd))
    if (!profiles) continue
    const { command, port } = profiles[profile] || {}
    if (!Array.isArray(command) || !command[0] || command.some(arg => typeof arg !== 'string') ||
        !Number.isInteger(port) || port < 1 || port > 65535 || ports.has(port)) {
      throw Error('Check the ' + profile + ' command and unique port for ' + name)
    }
    ports.add(port)
    jobs.push({ repo: name, cwd, command, port, profile })
  }
  if (!jobs.length) throw Error('No configured repositories in this workspace')
  return jobs
}

function listening(port) {
  return new Promise(resolve => {
    const client = net.connect(port, host)
    const finish = ready => { client.destroy(); resolve(ready) }
    client.once('connect', () => finish(true)).once('error', () => finish(false))
    client.setTimeout(500, () => finish(false))
  })
}

function stop(jobs) {
  for (const { child } of jobs) {
    if (child?.pid && child.exitCode === null && child.signalCode === null) {
      try { process.kill(-child.pid, 'SIGTERM') }
      catch (err) { if (err.code !== 'ESRCH') throw err }
    }
  }
}

async function run({ workspace, action }) {
  let jobs = stacks.get(workspace)
  if (action === 'stop') {
    stop(jobs || [])
    stacks.delete(workspace)
    return []
  }
  if (action !== 'status') {
    if (!['dev', 'prod'].includes(action)) throw Error('Invalid profile')
    if (jobs && jobs[0].profile !== action) throw Error('Stop before changing profiles')
    if (!jobs) {
      jobs = plan(workspace, action)
      for (const job of jobs) {
        if ([...stacks.values()].some(group => group.some(j => j.port === job.port)) ||
            await listening(job.port)) throw Error('Port already in use: ' + job.port)
      }
      stacks.set(workspace, jobs)
      try {
        for (const job of jobs) {
          const [bin, ...args] = job.command
          job.child = spawn(bin, args, { cwd: job.cwd, detached: true, stdio: 'ignore' })
          await once(job.child, 'spawn')
        }
      } catch (err) {
        stop(jobs)
        stacks.delete(workspace)
        throw err
      }
    }
  }
  return Promise.all((jobs || []).map(async ({ child, repo, port, profile }) => {
    const ready = await listening(port)
    if (child.exitCode !== null || child.signalCode !== null) {
      throw Error(repo + ' exited. Stop the stack before retrying.')
    }
    return { repo, profile, ready, browserUrl: 'http://' + host + ':' + port }
  }))
}

let queue = Promise.resolve()
const server = http.createServer(async (req, res) => {
  let body = ''
  for await (const chunk of req) body += chunk
  queue = queue.then(async () => {
    try {
      if (req.method !== 'POST' || req.url !== '/stack') throw Error('Invalid request')
      res.end(JSON.stringify({ stacks: await run(JSON.parse(body)) }))
    } catch (err) {
      res.end(JSON.stringify({ error: err.message }))
    }
    if (!stacks.size && server.listening) {
      fs.rmSync(endpoint, { force: true })
      server.close()
    }
  })
})
server.listen(socket, () => fs.writeFileSync(endpoint, socket))
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => {
  for (const jobs of stacks.values()) stop(jobs)
  server.close()
})
