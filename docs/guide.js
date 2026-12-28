// Only the two local examples change. Selecting a draft does not save a preference.
const hero = document.querySelector('.hero')
const pin = document.getElementById('pin')
const note = document.getElementById('note')
const scene = hero.querySelector('.scene')
const toggle = document.getElementById('switch')
const takes = Array.from(scene.querySelectorAll('.take'))
const photographs = hero.querySelectorAll('.land > img')

function showNote(open) {
  pin.setAttribute('aria-expanded', String(open))
  note.setAttribute('aria-hidden', String(!open))
}

function showFrame(index) {
  const snow = index === 1
  hero.classList.toggle('snow', snow)
  takes.forEach((button, i) => {
    button.setAttribute('aria-pressed', String(index === i))
    photographs[i].setAttribute('aria-hidden', String(index !== i))
  })
  const title = document.createElement('em')
  title.lang = 'en'
  title.textContent = snow ? 'Ascent' : 'Offshore'
  hero.querySelector('.numberline b').textContent = snow ? '02' : '01'
  hero.querySelector('.numberline p').replaceChildren(snow ? '登高 ' : '出海 ', title)
  note.querySelector('.call-type').textContent = snow ? '下一稿 · 沿用偏好' : '选稿批注'
  document.getElementById('annotation').replaceChildren(
    snow ? '把亮色留给登山者，' : '我喜欢这点橙色。',
    document.createElement('br'),
    snow ? '山脊依然辽阔。' : '人很小，海才显得大。'
  )
  toggle.querySelector('span').textContent = snow ? '回看原稿' : '看看下一稿'
  showNote(true)
}

pin.addEventListener('click', () => showNote(pin.getAttribute('aria-expanded') !== 'true'))
toggle.addEventListener('click', () => showFrame(hero.classList.contains('snow') ? 0 : 1))
takes.forEach((button, index) => button.addEventListener('click', () => showFrame(index)))
scene.addEventListener('keydown', event => {
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
  event.preventDefault()
  const step = event.key === 'ArrowRight' ? 1 : -1
  const index = (takes.indexOf(event.target) + step + takes.length) % takes.length
  takes[index].focus()
  showFrame(index)
})
for (const widget of [pin, toggle, scene]) widget.hidden = false

// Keep the inline installation guide usable with scripting disabled.
const setup = document.getElementById('setup')
const inline = document.querySelector('#install .terminal')
if (typeof setup.showModal === 'function') {
  const commands = document.getElementById('commands')
  for (const original of [document.getElementById('requirements'), inline]) {
    const copy = original.cloneNode(true)
    copy.removeAttribute('id')
    copy.querySelectorAll('[id]').forEach(node => node.removeAttribute('id'))
    commands.append(copy)
  }
  for (const trigger of document.querySelectorAll('[data-install]')) {
    trigger.setAttribute('aria-haspopup', 'dialog')
    trigger.addEventListener('click', event => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
      event.preventDefault()
      setup.showModal()
    })
  }
  setup.querySelector('a').addEventListener('click', () => setup.close())
  setup.addEventListener('click', event => {
    if (event.target === setup) setup.close()
  })
}

function addCopy(target, place, label) {
  const button = document.createElement('button')
  const ready = target.id === 'prompt' ? '复制示例' : '复制'
  const status = document.getElementById(target.closest('dialog') ? 'dialog-status' : 'copy-status')
  const message = status.textContent
  button.type = 'button'
  button.textContent = ready
  button.setAttribute('aria-label', '复制' + label)
  button.className = 'copy'
  let reset
  button.addEventListener('click', async () => {
    clearTimeout(reset)
    try {
      await navigator.clipboard.writeText(target.textContent.trim())
      button.textContent = '已复制'
      status.textContent = label + '已复制'
    } catch {
      const selection = window.getSelection()
      const range = document.createRange()
      range.selectNodeContents(target)
      selection.removeAllRanges()
      selection.addRange(range)
      button.textContent = '请手动复制'
      status.textContent = '已选中' + label + '，请手动复制'
    }
    const reply = status.textContent
    reset = setTimeout(() => {
      button.textContent = ready
      if (status.textContent === reply) status.textContent = message
    }, 3200)
  })
  place.append(button)
}

for (const code of document.querySelectorAll('.terminal code')) {
  const row = code.parentElement
  addCopy(code, row, row.querySelector('span').textContent + '命令')
}
const promptExample = document.getElementById('prompt')
const controls = document.createElement('div')
controls.className = 'prompt-tools'
promptExample.after(controls)
addCopy(promptExample, controls, '比稿示例')
