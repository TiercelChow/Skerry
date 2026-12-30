import { createApp, type DirectiveBinding } from 'vue'
import { createPinia } from 'pinia'
import {
  ElButton,
  ElContainer,
  ElDialog,
  ElEmpty,
  ElForm,
  ElFormItem,
  ElIcon,
  ElInput,
  ElMain,
  ElOption,
  ElSelect,
  ElTag,
  ElMessage,
} from 'element-plus'
import './styles/element-base.css'
import './styles/motion.css'
import './styles/knowledge.css'
import './styles/mermaid.css'
import './styles/syntax-highlight.css'
import App from './App.vue'
import router from './router'
import { attachGlassLens, detachGlassLens } from './utils/glassOptics'
import { applyDisplayPlatform } from './utils/displayPlatform'

// Apply saved theme and OS rendering hint BEFORE app mount to prevent visual flash
const savedTheme = localStorage.getItem('theme') as 'light' | 'dark' | 'eye-care' | null
document.documentElement.setAttribute('data-theme', savedTheme || 'light')
applyDisplayPlatform(document, navigator)

const app = createApp(App)

const elementComponents = {
  ElButton,
  ElContainer,
  ElDialog,
  ElEmpty,
  ElForm,
  ElFormItem,
  ElIcon,
  ElInput,
  ElMain,
  ElOption,
  ElSelect,
  ElTag,
}
for (const [name, component] of Object.entries(elementComponents)) {
  app.component(name, component)
}

let lastRuntimeErrorAt = 0
app.config.errorHandler = (err, _instance, info) => {
  console.error('[Skerry UI Error]', info, err)
  const now = Date.now()
  if (now - lastRuntimeErrorAt > 4000) {
    lastRuntimeErrorAt = now
    ElMessage.error('页面出现意外异常，可刷新页面恢复；若持续出现请查看控制台或反馈 Issue')
  }
}

app.use(createPinia())
app.use(router)
app.directive('glass-lens', {
  mounted: (host: HTMLElement, binding: DirectiveBinding) => {
    attachGlassLens(host, { mode: binding.value === 'css' ? 'css' : 'auto' })
  },
  beforeUnmount: detachGlassLens,
})

app.mount('#app')
