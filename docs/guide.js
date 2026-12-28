// The examples stay on the page. Only an explicit copy action uses the clipboard.
const status = document.getElementById('copy-status')
const copier = (target, place, label) => {
  const button = document.createElement('button')
  button.type = 'button'
  const ready = target.id === 'prompt' ? '复制示例' : '复制'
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
    reset = setTimeout(() => {
      button.textContent = ready
      status.textContent = ''
    }, 3200)
  })
  place.append(button)
}
for (const code of document.querySelectorAll('.terminal code')) {
  const row = code.parentElement
  copier(code, row, row.querySelector('span').textContent + '命令')
}
const promptExample = document.getElementById('prompt')
const controls = document.createElement('div')
controls.className = 'prompt-tools'
promptExample.after(controls)
copier(promptExample, controls, '比稿示例')
