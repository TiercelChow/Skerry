import type { Element, ElementContent, Root as HastRoot, Text as HastText } from 'hast'
import type { Root as MdastRoot } from 'mdast'
import rehypeKatex from 'rehype-katex'
import rehypeRaw from 'rehype-raw'
import rehypeSanitize, { defaultSchema, type Options as SanitizeSchema } from 'rehype-sanitize'
import rehypeStringify from 'rehype-stringify'
import remarkFrontmatter from 'remark-frontmatter'
import remarkGfm from 'remark-gfm'
import remarkMath from 'remark-math'
import remarkParse from 'remark-parse'
import remarkRehype from 'remark-rehype'
import { unified } from 'unified'
import { markdownDocumentHash, normalizeHeadingAnchor } from './headingAnchors.ts'

export { normalizeHeadingAnchor } from './headingAnchors.ts'

export interface MarkdownRenderOptions {
  documentKey?: string
  resolveEmbed?: (target: string) => string | null
  resolveImage?: (href: string) => string | null
  resourceContext?: MarkdownResourceContext
}

export interface MarkdownResourceContext {
  noteDir: string
  rootDir: string
}

export interface MarkdownHeading {
  id: string
  anchor: string
  label: string
  depth: number
}

export interface MarkdownDiagnostic {
  kind: 'parse' | 'math'
  message: string
  source?: string
}

export interface RenderedMarkdown {
  html: string
  headings: MarkdownHeading[]
  diagnostics: MarkdownDiagnostic[]
}

interface PositionLike {
  start?: { offset?: number }
  end?: { offset?: number }
}

interface MdastNode {
  type: string
  value?: string
  depth?: number
  url?: string
  alt?: string
  title?: string | null
  position?: PositionLike
  data?: {
    hName?: string
    hProperties?: Record<string, unknown>
    hChildren?: Array<{ type: 'text'; value: string }>
  }
  children?: MdastNode[]
}

const protectedMdastTypes = new Set([
  'code',
  'inlineCode',
  'html',
  'yaml',
  'toml',
  'math',
  'inlineMath',
])

const inlineParentTypes = new Set([
  'paragraph',
  'heading',
  'emphasis',
  'strong',
  'delete',
  'link',
  'tableCell',
])

const imageExtensionPattern = /\.(?:avif|bmp|gif|jpe?g|png|svg|webp)(?:[?#].*)?$/i

function isLocalHref(href: string): boolean {
  return !/^(?:[a-z][a-z\d+.-]*:|\/\/|#|data:|blob:)/i.test(href)
}

function safeDecodeHref(href: string): string {
  try {
    return decodeURIComponent(href)
  } catch {
    return href
  }
}

function resolveRelativePath(baseDir: string, relative: string): string {
  const parts = baseDir ? baseDir.split('/') : []
  for (const segment of relative.replace(/^\.\//, '').split('/')) {
    if (!segment || segment === '.') continue
    if (segment === '..') parts.pop()
    else parts.push(segment)
  }
  return parts.join('/')
}

function localFileUrl(path: string): string {
  return `/v1/reader/raw?path=${encodeURIComponent(path)}`
}

function resolveContextEmbed(target: string, context?: MarkdownResourceContext): string | null {
  if (!context) return null
  return localFileUrl(resolveRelativePath(context.rootDir, target.replace(/^\//, '')))
}

function resolveContextImage(href: string, context?: MarkdownResourceContext): string | null {
  if (!context) return null
  if (href.startsWith('/v1/reader/raw')) return href
  const source = safeDecodeHref(href.split('#')[0])
  return localFileUrl(resolveRelativePath(context.noteDir, source))
}

function walkMdast(node: MdastNode, visitor: (node: MdastNode, parent?: MdastNode) => void, parent?: MdastNode) {
  visitor(node, parent)
  node.children?.forEach((child) => walkMdast(child, visitor, node))
}

function mergeRanges(ranges: Array<[number, number]>): Array<[number, number]> {
  const sorted = ranges
    .filter(([start, end]) => end > start)
    .sort((a, b) => a[0] - b[0])
  const merged: Array<[number, number]> = []
  for (const range of sorted) {
    const previous = merged[merged.length - 1]
    if (previous && range[0] <= previous[1]) previous[1] = Math.max(previous[1], range[1])
    else merged.push([...range])
  }
  return merged
}

function findUnescapedDoubleDollar(text: string): number {
  let inBacktick = 0
  for (let index = 0; index < text.length; index += 1) {
    const ch = text[index]
    if (ch === '`') {
      let ticks = 1
      while (index + ticks < text.length && text[index + ticks] === '`') ticks += 1
      if (inBacktick === 0) inBacktick = ticks
      else if (inBacktick === ticks) inBacktick = 0
      index += ticks - 1
      continue
    }
    if (inBacktick > 0) continue
    if (ch === '\\') {
      index += 1
      continue
    }
    if (ch === '$' && text[index + 1] === '$') return index
  }
  return -1
}

const bareDisplayMathEnvOpenPattern = /^([ \t]*(?:>[ \t]*)*)\\begin\{(equation\*?|align\*?|gather\*?)\}[ \t]*$/
const gfmTableDelimiterPattern = /^[ \t]*(?:>[ \t]*)*\|?[ \t]*:?-{3,}:?[ \t]*(?:\|[ \t]*:?-{3,}:?[ \t]*)+\|?[ \t]*$/

function isCurrencyPricePrefix(text: string): boolean {
  return /^\d(?:[\d,.]*)(?:\/[A-Za-z\u4e00-\u9fff·]+|[万亿元]|美元|[KMBT]\b)/.test(text)
}

/**
 * Inside a GFM table row, an unescaped `|` inside `$...$` (such as `$|V|$` or
 * `$P(x | y)$`) is split into a column separator by remark-gfm before
 * remark-math runs. Replace bare single `|` inside short non-currency inline
 * math spans with `\vert ` while preserving already-escaped `\|` norms and code.
 */
function escapePipesInTableMathRow(line: string): string {
  if (!line.includes('$') || !line.includes('|')) return line
  let out = ''
  let index = 0
  while (index < line.length) {
    const ch = line[index]
    if (ch === '`') {
      let ticks = 1
      while (index + ticks < line.length && line[index + ticks] === '`') ticks += 1
      const fence = '`'.repeat(ticks)
      const close = line.indexOf(fence, index + ticks)
      if (close >= 0) {
        out += line.slice(index, close + ticks)
        index = close + ticks
        continue
      }
      out += fence
      index += ticks
      continue
    }
    if (ch === '\\') {
      out += line.slice(index, index + 2)
      index += 2
      continue
    }
    if (ch === '$' && line[index + 1] !== '$') {
      const rest = line.slice(index + 1)
      if (isCurrencyPricePrefix(rest)) {
        out += ch
        index += 1
        continue
      }
      // Find matching unescaped single `$` on the same row.
      let close = -1
      for (let scan = index + 1; scan < line.length; scan += 1) {
        if (line[scan] === '\\') {
          scan += 1
          continue
        }
        if (line[scan] === '`') break
        if (line[scan] === '$') {
          if (line[scan + 1] === '$') break
          close = scan
          break
        }
      }
      if (close > index + 1) {
        const body = line.slice(index + 1, close)
        if (
          body.includes('|')
          && body.length <= 160
          && !/[，。；：]/.test(body)
          && !/^\s|\s$/.test(body)
        ) {
          const rewritten = body.replace(/(?<!\\)\|/g, '\\vert ')
          out += `$${rewritten}$`
          index = close + 1
          continue
        }
      }
    }
    out += ch
    index += 1
  }
  return out
}

/**
 * Normalize display-math blocks and table-cell math pipes before parsing:
 * 1. Multi-line `$$...$$` blocks with TeX on the opening/closing delimiter line
 *    (remark-math otherwise treats `\begin{aligned}` as a fence info string).
 * 2. Standalone single-line `$$...$$` paragraphs (remark-math otherwise renders
 *    them as cramped inline math instead of centered `.katex-display` blocks).
 * 3. Bare `\begin{equation|align|gather}*?...\end{...}` blocks without `$$`.
 * 4. Unescaped `|` inside `$...$` within GFM table rows.
 * Skips YAML/TOML frontmatter and fenced code blocks.
 */
function normalizeDisplayMath(source: string): string {
  if (!source.includes('$$') && !source.includes('\\begin{') && !(source.includes('|') && source.includes('$'))) {
    return source
  }
  const newline = source.includes('\r\n') ? '\r\n' : '\n'
  const lines = source.split(/\r?\n/)
  const output: string[] = []
  let index = 0

  if (lines.length > 0 && /^(?:---|\+\+\+)[ \t]*$/.test(lines[0])) {
    const marker = lines[0].trim()
    output.push(lines[0])
    index = 1
    while (index < lines.length) {
      output.push(lines[index])
      if (lines[index].trim() === marker) {
        index += 1
        break
      }
      index += 1
    }
  }

  let codeFenceChar = ''
  let codeFenceLength = 0
  let inTable = false

  while (index < lines.length) {
    const line = lines[index]
    if (codeFenceChar) {
      output.push(line)
      const closeMatch = /^[ \t]*(?:>[ \t]*)*(`{3,}|~{3,})[ \t]*$/.exec(line)
      if (closeMatch && closeMatch[1][0] === codeFenceChar && closeMatch[1].length >= codeFenceLength) {
        codeFenceChar = ''
        codeFenceLength = 0
      }
      index += 1
      continue
    }

    const fenceMatch = /^[ \t]*(?:>[ \t]*)*(`{3,}|~{3,})/.exec(line)
    if (fenceMatch) {
      const fence = fenceMatch[1]
      const afterFence = line.slice(fenceMatch[0].length)
      if (fence[0] !== '`' || !afterFence.includes('`')) {
        codeFenceChar = fence[0]
        codeFenceLength = fence.length
        inTable = false
        output.push(line)
        index += 1
        continue
      }
    }

    // Track GFM tables so we only escape bare `|` inside `$...$` on real table rows.
    if (gfmTableDelimiterPattern.test(line)) {
      inTable = true
      output.push(line)
      index += 1
      continue
    }
    const isTableHeader = index + 1 < lines.length && line.includes('|') && gfmTableDelimiterPattern.test(lines[index + 1])
    if (isTableHeader || (inTable && line.includes('|') && line.trim().length > 0)) {
      output.push(escapePipesInTableMathRow(line))
      index += 1
      continue
    }
    inTable = false

    // Standalone single-line `$$...$$` display math on its own line (with optional indent / blockquote prefix).
    const singleLineMatch = /^([ \t]*(?:>[ \t]*)*)\$\$(.+)\$\$[ \t]*$/.exec(line)
    if (singleLineMatch && findUnescapedDoubleDollar(singleLineMatch[2]) < 0) {
      const prefix = singleLineMatch[1]
      const body = singleLineMatch[2].trim()
      if (body.length > 0) {
        output.push(`${prefix}$$`)
        output.push(`${prefix}${body}`)
        output.push(`${prefix}$$`)
        index += 1
        continue
      }
    }

    // Multi-line `$$...$$` block with optional inline content on opening or closing delimiter line.
    const openMatch = /^([ \t]*(?:>[ \t]*)*)\$\$(.*)$/.exec(line)
    if (openMatch && findUnescapedDoubleDollar(openMatch[2]) < 0) {
      const prefix = openMatch[1]
      const openBody = openMatch[2].trim()
      let closeIndex = -1
      let closeBody = ''
      let closeTrailing = ''

      for (let scan = index + 1; scan < lines.length; scan += 1) {
        const candidate = lines[scan]
        const candidateFence = /^[ \t]*(?:>[ \t]*)*(`{3,}|~{3,})/.exec(candidate)
        if (candidateFence && (candidateFence[1][0] !== '`' || !candidate.slice(candidateFence[0].length).includes('`'))) {
          break
        }
        const stripped = /^[ \t]*(?:>[ \t]*)*(.*)$/.exec(candidate)?.[1] ?? candidate
        const dollarAt = findUnescapedDoubleDollar(stripped)
        if (dollarAt >= 0) {
          closeIndex = scan
          closeBody = stripped.slice(0, dollarAt).trim()
          closeTrailing = stripped.slice(dollarAt + 2).trim()
          break
        }
      }

      if (closeIndex > index) {
        if (openBody.length === 0 && closeBody.length === 0 && closeTrailing.length === 0) {
          for (let cursor = index; cursor <= closeIndex; cursor += 1) output.push(lines[cursor])
        } else {
          output.push(`${prefix}$$`)
          if (openBody.length > 0) output.push(`${prefix}${openBody}`)
          for (let cursor = index + 1; cursor < closeIndex; cursor += 1) output.push(lines[cursor])
          if (closeBody.length > 0) output.push(`${prefix}${closeBody}`)
          output.push(`${prefix}$$`)
          if (closeTrailing.length > 0) output.push(`${prefix}${closeTrailing}`)
        }
        index = closeIndex + 1
        continue
      }
    }

    // Bare top-level LaTeX display environments (`\begin{align}...\end{align}`, etc.) without `$$`.
    const envMatch = bareDisplayMathEnvOpenPattern.exec(line)
    if (envMatch) {
      const prefix = envMatch[1]
      const envName = envMatch[2]
      const endPattern = new RegExp(`^[ \\t]*(?:>[ \\t]*)*\\\\end\\{${envName.replace('*', '\\*')}\\}[ \\t]*$`)
      let closeIndex = -1
      for (let scan = index + 1; scan < lines.length; scan += 1) {
        const candidate = lines[scan]
        const candidateFence = /^[ \t]*(?:>[ \t]*)*(`{3,}|~{3,})/.exec(candidate)
        if (candidateFence && (candidateFence[1][0] !== '`' || !candidate.slice(candidateFence[0].length).includes('`'))) {
          break
        }
        if (endPattern.test(candidate)) {
          closeIndex = scan
          break
        }
      }
      if (closeIndex > index) {
        output.push(`${prefix}$$`)
        for (let cursor = index; cursor <= closeIndex; cursor += 1) output.push(lines[cursor])
        output.push(`${prefix}$$`)
        index = closeIndex + 1
        continue
      }
    }

    output.push(line)
    index += 1
  }

  return output.join(newline)
}

const CJK_STRONG_OPEN_PAD = '\uE000 '
const CJK_STRONG_CLOSE_PAD = ' \uE000'

/**
 * CommonMark rejects `**...**` when a closing `**` sits between punctuation and
 * a CJK/word character (`**子词切分（Subword）**范式`), or when an opening `**`
 * sits between a CJK/word character and punctuation (`用来**”修饰“**一个`), and
 * when two such spans appear in one paragraph it even inverts the bolding.
 * Pad only those exact boundary sites with a private-use space sentinel outside
 * protected code/math/HTML ranges, then strip the sentinel from MDAST text nodes.
 */
function padCjkStrongInText(source: string): string {
  if (!source.includes('**')) return source
  const ranges = collectProtectedSourceRanges(source)

  // Collect all unescaped exact `**` positions outside protected ranges.
  interface Candidate {
    index: number
    canOpen: boolean
    canClose: boolean
    prev: string
    next: string
    paragraph: number
  }
  const candidates: Candidate[] = []
  let rangeIndex = 0
  let paragraph = 0
  let index = 0
  while (index < source.length) {
    const range = ranges[rangeIndex]
    if (range && index === range[0]) {
      const slice = source.slice(range[0], range[1])
      if (/\r?\n[ \t]*\r?\n/.test(slice)) paragraph += 1
      index = range[1]
      rangeIndex += 1
      continue
    }
    if (source[index] === '\n') {
      const blank = source.slice(index).match(/^\n[ \t]*\r?\n/)
      if (blank) {
        paragraph += 1
        index += blank[0].length
        continue
      }
      index += 1
      continue
    }
    if (source[index] === '\\') {
      index += 2
      continue
    }
    if (source[index] === '*' && source[index + 1] === '*') {
      let runEnd = index + 2
      while (runEnd < source.length && source[runEnd] === '*') runEnd += 1
      if (runEnd - index === 2) {
        const prev = index > 0 ? source[index - 1] : ''
        const next = index + 2 < source.length ? source[index + 2] : ''
        const canOpen = Boolean(next) && !/\s/.test(next)
        const canClose = Boolean(prev) && !/\s/.test(prev)
        if (canOpen || canClose) {
          candidates.push({ index, canOpen, canClose, prev, next, paragraph })
        }
      }
      index = runEnd
      continue
    }
    index += 1
  }

  if (candidates.length < 2) return source

  // Pair openers and closers within each paragraph and record boundary inserts.
  const inserts: Array<{ at: number; text: string }> = []
  let open: Candidate | null = null
  for (const cand of candidates) {
    if (open && cand.paragraph !== open.paragraph) open = null
    if (open && cand.canClose && cand.index > open.index + 2) {
      if (/[\p{L}\p{N}]/u.test(open.prev) && /[\p{P}\p{S}]/u.test(open.next) && open.next !== '*') {
        inserts.push({ at: open.index, text: CJK_STRONG_OPEN_PAD })
      }
      if (/[\p{P}\p{S}]/u.test(cand.prev) && cand.prev !== '*' && /[\p{L}\p{N}]/u.test(cand.next)) {
        inserts.push({ at: cand.index + 2, text: CJK_STRONG_CLOSE_PAD })
      }
      open = null
      continue
    }
    if (!open && cand.canOpen) {
      open = cand
    }
  }

  if (!inserts.length) return source
  inserts.sort((a, b) => a.at - b.at)
  let out = ''
  let cursor = 0
  for (const ins of inserts) {
    out += source.slice(cursor, ins.at) + ins.text
    cursor = ins.at
  }
  out += source.slice(cursor)
  return out
}

function stripCjkStrongPadding(tree: MdastNode) {
  walkMdast(tree, (node) => {
    if (node.type !== 'text' || !node.value || !node.value.includes('\uE000')) return
    node.value = node.value.replace(/\uE000 | \uE000|\uE000/g, '')
  })
}

function normalizeAlternativeMathInText(text: string): string {
  return text
    .replace(/\\\[([\s\S]*?)\\\]/g, (match, body: string, offset: number, full: string) => {
      // Do not treat Markdown-escaped array subscripts such as `a\[i\]` or `S\[i-1\]` as display math.
      const before = offset > 0 ? full[offset - 1] : ''
      if (before && /[A-Za-z0-9_)\]]/.test(before) && !/[\r\n]/.test(body)) return match
      const trimmed = body.trim()
      if (!trimmed) return match
      return `\n\n$$\n${trimmed}\n$$\n\n`
    })
    .replace(/\\\(([^\r\n]*?)\\\)/g, (_match, body: string) => `$${body}$`)
}

function collectProtectedSourceRanges(source: string): Array<[number, number]> {
  const protectionParser = unified()
    .use(remarkParse)
    .use(remarkFrontmatter, ['yaml', 'toml'])
    .use(remarkGfm)
    .use(remarkMath)
  const tree = protectionParser.parse(source) as MdastRoot
  const ranges: Array<[number, number]> = []
  walkMdast(tree as MdastNode, (node) => {
    if (!protectedMdastTypes.has(node.type)) return
    const start = node.position?.start?.offset
    const end = node.position?.end?.offset
    if (typeof start === 'number' && typeof end === 'number') ranges.push([start, end])
  })
  return mergeRanges(ranges)
}

/** Remove Obsidian comments across paragraphs while preserving offsets/newlines. */
function stripObsidianComments(source: string): string {
  if (!source.includes('%%')) return source
  const ranges = collectProtectedSourceRanges(source)
  let rangeIndex = 0
  let inComment = false
  let index = 0
  let result = ''

  while (index < source.length) {
    const range = ranges[rangeIndex]
    if (range && index === range[0]) {
      const protectedText = source.slice(range[0], range[1])
      result += inComment
        ? protectedText.replace(/[^\r\n]/g, ' ')
        : protectedText
      index = range[1]
      rangeIndex += 1
      continue
    }
    if (source.startsWith('%%', index)) {
      inComment = !inComment
      result += '  '
      index += 2
      continue
    }
    const character = source[index]
    result += inComment && character !== '\n' && character !== '\r' ? ' ' : character
    index += 1
  }
  return result
}

/** Convert MathJax-style delimiters only outside code, HTML and existing math. */
function normalizeAlternativeMath(source: string): string {
  if (!source.includes('\\(') && !source.includes('\\[')) return source
  const ranges = collectProtectedSourceRanges(source)

  let cursor = 0
  let normalized = ''
  for (const [start, end] of ranges) {
    normalized += normalizeAlternativeMathInText(source.slice(cursor, start))
    normalized += source.slice(start, end)
    cursor = end
  }
  normalized += normalizeAlternativeMathInText(source.slice(cursor))
  return normalized
}

function textNode(value: string): MdastNode {
  return { type: 'text', value }
}

function appendNode(nodes: MdastNode[], node: MdastNode) {
  if (node.type === 'text' && !node.value) return
  const previous = nodes[nodes.length - 1]
  if (previous?.type === 'text' && node.type === 'text') previous.value = `${previous.value ?? ''}${node.value ?? ''}`
  else nodes.push(node)
}

function wikiHref(target: string): string {
  const trimmed = target.trim()
  if (trimmed.startsWith('#')) return trimmed
  const match = /^([^#]*)(#.*)?$/.exec(trimmed)
  const path = match?.[1] ?? trimmed
  const anchor = match?.[2] ?? ''
  if (!path || /\.[a-z\d]+$/i.test(path)) return `${path}${anchor}`
  return `${path}.md${anchor}`
}

function parseEmbedSize(alias: string | undefined): { width?: number; height?: number } {
  if (!alias) return {}
  const match = /^(\d+)(?:x(\d+))?$/i.exec(alias.trim())
  if (!match) return {}
  const width = Number(match[1])
  const height = match[2] ? Number(match[2]) : undefined
  return { width, height }
}

function wikiNode(raw: string, options: MarkdownRenderOptions): MdastNode | null {
  const embed = raw.startsWith('!')
  const content = raw.slice(embed ? 3 : 2, -2)
  const separator = content.indexOf('|')
  const target = (separator >= 0 ? content.slice(0, separator) : content).trim()
  const alias = separator >= 0 ? content.slice(separator + 1).trim() : undefined
  if (!target) return null

  if (embed && imageExtensionPattern.test(target)) {
    const src = options.resolveEmbed?.(target)
      ?? resolveContextEmbed(target, options.resourceContext)
      ?? target
    const size = parseEmbedSize(alias)
    return {
      type: 'image',
      url: src,
      alt: target.split('/').slice(-1)[0] ?? target,
      data: {
        hProperties: {
          dataObsidianEmbed: target,
          ...(size.width ? { width: size.width } : {}),
          ...(size.height ? { height: size.height } : {}),
        },
      },
    }
  }

  if (embed) {
    return {
      type: 'link',
      url: wikiHref(target),
      children: [textNode(alias || target)],
      data: {
        hProperties: {
          className: ['internal-link', 'internal-embed'],
          dataWikiTarget: target,
          dataWikiEmbed: true,
        },
      },
    }
  }

  return {
    type: 'link',
    url: wikiHref(target),
    children: [textNode(alias || target)],
    data: {
      hProperties: {
        className: ['internal-link'],
        dataWikiTarget: target,
      },
    },
  }
}

type InlineState = 'normal' | 'highlight' | 'comment'

/** Parse Obsidian inline syntax while retaining Markdown/Math nodes between markers. */
function transformObsidianInline(children: MdastNode[], options: MarkdownRenderOptions): MdastNode[] {
  const output: MdastNode[] = []
  let buffered: MdastNode[] = []
  let state: InlineState = 'normal'

  const destination = () => state === 'highlight' ? buffered : output
  const append = (node: MdastNode) => appendNode(destination(), node)

  for (const child of children) {
    if (child.type !== 'text') {
      if (state !== 'comment') append(child)
      continue
    }

    const value = child.value ?? ''
    let cursor = 0
    while (cursor < value.length) {
      if (state === 'comment') {
        const end = value.indexOf('%%', cursor)
        if (end < 0) {
          cursor = value.length
          continue
        }
        state = 'normal'
        cursor = end + 2
        continue
      }

      const commentAt = value.indexOf('%%', cursor)
      const highlightAt = value.indexOf('==', cursor)
      const embedAt = value.indexOf('![[', cursor)
      const linkAt = value.indexOf('[[', cursor)
      const candidates = [commentAt, highlightAt, embedAt, linkAt].filter((index) => index >= 0)
      if (!candidates.length) {
        append(textNode(value.slice(cursor)))
        cursor = value.length
        continue
      }

      const next = Math.min(...candidates)
      append(textNode(value.slice(cursor, next)))
      if (next === commentAt) {
        if (state === 'highlight') buffered = []
        state = 'comment'
        cursor = next + 2
        continue
      }
      if (next === highlightAt) {
        if (state === 'highlight') {
          output.push({
            type: 'obsidianHighlight',
            children: buffered,
            data: { hName: 'mark' },
          })
          buffered = []
          state = 'normal'
        } else {
          state = 'highlight'
        }
        cursor = next + 2
        continue
      }

      const wikiStart = next === embedAt ? embedAt : linkAt
      const close = value.indexOf(']]', wikiStart + (wikiStart === embedAt ? 3 : 2))
      if (close < 0) {
        append(textNode(value.slice(next)))
        cursor = value.length
        continue
      }
      const raw = value.slice(wikiStart, close + 2)
      append(wikiNode(raw, options) ?? textNode(raw))
      cursor = close + 2
    }
  }

  if (state === 'highlight') {
    appendNode(output, textNode('=='))
    buffered.forEach((node) => appendNode(output, node))
  } else if (state === 'comment') {
    appendNode(output, textNode('%%'))
  }
  return output
}

function splitInlineAtFirstNewline(children: MdastNode[]): [MdastNode[], MdastNode[]] {
  const before: MdastNode[] = []
  const after: MdastNode[] = []
  let split = false
  for (const child of children) {
    if (!split && child.type === 'text') {
      const value = child.value ?? ''
      const index = value.indexOf('\n')
      if (index >= 0) {
        appendNode(before, textNode(value.slice(0, index)))
        appendNode(after, textNode(value.slice(index + 1)))
        split = true
        continue
      }
    }
    appendNode(split ? after : before, child)
  }
  return [before, after]
}

function transformCallout(node: MdastNode): boolean {
  if (node.type !== 'blockquote' || !node.children?.length) return false
  const firstParagraph = node.children[0]
  if (firstParagraph.type !== 'paragraph' || !firstParagraph.children?.length) return false
  const firstText = firstParagraph.children[0]
  if (firstText.type !== 'text') return false
  const match = /^\[!([^\]]+)\]([+-])?[ \t]*/.exec(firstText.value ?? '')
  if (!match) return false

  const type = match[1].trim().toLowerCase().replace(/[^a-z\d_-]/g, '-') || 'note'
  const fold = match[2]
  firstText.value = (firstText.value ?? '').slice(match[0].length)
  const [title, firstBody] = splitInlineAtFirstNewline(firstParagraph.children)
  const titleChildren = title.length ? title : [textNode(match[1].trim().toUpperCase())]
  const bodyChildren: MdastNode[] = []
  if (firstBody.length) bodyChildren.push({ type: 'paragraph', children: firstBody })
  bodyChildren.push(...node.children.slice(1))

  node.type = 'obsidianCallout'
  node.data = {
    hName: fold ? 'details' : 'div',
    hProperties: {
      className: ['callout', `callout-${type}`],
      ...(fold === '+' ? { open: true } : {}),
    },
  }
  node.children = [
    {
      type: 'obsidianCalloutTitle',
      children: titleChildren,
      data: {
        hName: fold ? 'summary' : 'div',
        hProperties: { className: ['callout-title'] },
      },
    },
    {
      type: 'obsidianCalloutContent',
      children: bodyChildren,
      data: {
        hName: 'div',
        hProperties: { className: ['callout-content'] },
      },
    },
  ]
  return true
}

function restoreCurrencyPairs(tree: MdastNode, source: string) {
  walkMdast(tree, (node) => {
    if (node.type !== 'inlineMath') return
    const value = node.value ?? ''
    const startsWithCurrency = /^\d(?:[\d,.]*)(?:\s|[，。,:;~～\-–)）%]|\/[A-Za-z\u4e00-\u9fff·]+|[万亿元]|美元|\*\*|[KMBT]\b)/.test(value)
    if (!startsWithCurrency) return
    const start = node.position?.start?.offset
    const end = node.position?.end?.offset
    if (typeof start !== 'number' || typeof end !== 'number') return
    const followedByDigit = /\d/.test(source[end] ?? '')
    const nonTexCjkCount = (value.replace(/\\(?:text|mathrm|operatorname)\{[^}]*\}/g, '').match(/[\u4e00-\u9fff]/g) ?? []).length
    if (!followedByDigit && nonTexCjkCount < 3) return
    node.type = 'text'
    node.value = source.slice(start, end)
    delete node.data
  })
}

function isEscapedDoubleStar(node: MdastNode, offsetInNode: number, source: string): boolean {
  const start = node.position?.start?.offset
  const end = node.position?.end?.offset
  if (typeof start !== 'number' || typeof end !== 'number') return false
  const raw = source
    .slice(start, end)
    .replace(/\uE000 | \uE000|\uE000/g, '')
  if (!raw.includes('\\*')) return false
  // When raw equals value length (no escapes before offset), direct check suffices.
  if (raw.length === (node.value?.length ?? 0)) return false
  // Walk raw and value in parallel to determine if the `*` at offsetInNode was backslash-escaped.
  let vIdx = 0
  for (let rIdx = 0; rIdx < raw.length; rIdx += 1) {
    if (raw[rIdx] === '\\' && rIdx + 1 < raw.length) {
      if (vIdx === offsetInNode) return true
      rIdx += 1
      vIdx += 1
      continue
    }
    if (vIdx === offsetInNode) return false
    vIdx += 1
  }
  return false
}

/**
 * CommonMark rejects `**...**` when a closing `**` is preceded by CJK/ASCII
 * punctuation (such as `）`, `”`, `]`) and immediately followed by CJK text
 * (e.g. `**子词切分（Subword Tokenization）**范式`), or when an opening `**` is
 * preceded by CJK text and followed by punctuation (`**”修饰“**`). Pair
 * unescaped literal `**...**` spans left in MDAST text nodes while preserving
 * embedded math, code and links.
 */
function transformCjkStrong(children: MdastNode[], source: string): MdastNode[] {
  const hasCandidate = children.some((child) => child.type === 'text' && (child.value ?? '').includes('**'))
  if (!hasCandidate) return children

  // Merge adjacent text nodes (e.g. after currency restoration) while preserving positions when single.
  const merged: MdastNode[] = []
  for (const child of children) {
    const prev = merged[merged.length - 1]
    if (prev?.type === 'text' && child.type === 'text') {
      prev.value = `${prev.value ?? ''}${child.value ?? ''}`
      prev.position = undefined
    } else {
      merged.push(child)
    }
  }

  interface StarMarker {
    nodeIndex: number
    offset: number
    canOpen: boolean
    canClose: boolean
  }

  const markers: StarMarker[] = []
  for (let nIdx = 0; nIdx < merged.length; nIdx += 1) {
    const node = merged[nIdx]
    if (node.type !== 'text') continue
    const value = node.value ?? ''
    let pos = 0
    while (pos < value.length) {
      const found = value.indexOf('**', pos)
      if (found < 0) break
      let runEnd = found + 2
      while (runEnd < value.length && value[runEnd] === '*') runEnd += 1
      if (runEnd - found === 2 && !isEscapedDoubleStar(node, found, source)) {
        const prevChar = found > 0 ? value[found - 1] : (nIdx > 0 ? 'X' : '')
        const nextChar = found + 2 < value.length ? value[found + 2] : (nIdx + 1 < merged.length ? 'X' : '')
        const canOpen = Boolean(nextChar) && !/\s/.test(nextChar)
        const canClose = Boolean(prevChar) && !/\s/.test(prevChar)
        if (canOpen || canClose) markers.push({ nodeIndex: nIdx, offset: found, canOpen, canClose })
      }
      pos = runEnd
    }
  }
  if (markers.length < 2) return children

  // Greedily pair openers and closers left-to-right.
  const pairs: Array<[StarMarker, StarMarker]> = []
  let open: StarMarker | null = null
  for (const marker of markers) {
    if (open && marker.canClose) {
      const nonEmpty = marker.nodeIndex > open.nodeIndex || marker.offset > open.offset + 2
      if (nonEmpty) {
        pairs.push([open, marker])
        open = null
        continue
      }
    }
    if (!open && marker.canOpen) {
      open = marker
    }
  }
  if (!pairs.length) return children

  // Reconstruct child list wrapping each matched pair in an MDAST `strong` node.
  const output: MdastNode[] = []
  let pairIndex = 0
  let inStrong = false
  let buffer: MdastNode[] = []

  const emit = (node: MdastNode) => appendNode(inStrong ? buffer : output, node)

  for (let nIdx = 0; nIdx < merged.length; nIdx += 1) {
    const node = merged[nIdx]
    if (node.type !== 'text') {
      emit(node)
      continue
    }
    const value = node.value ?? ''
    let cursor = 0
    while (cursor < value.length) {
      const pair = pairs[pairIndex]
      const target = pair ? (inStrong ? pair[1] : pair[0]) : null
      if (!target || target.nodeIndex !== nIdx) {
        emit(textNode(value.slice(cursor)))
        cursor = value.length
        continue
      }
      if (target.offset > cursor) emit(textNode(value.slice(cursor, target.offset)))
      cursor = target.offset + 2
      if (!inStrong) {
        inStrong = true
        buffer = []
      } else {
        output.push({ type: 'strong', children: buffer })
        buffer = []
        inStrong = false
        pairIndex += 1
      }
    }
  }
  if (inStrong) {
    appendNode(output, textNode('**'))
    buffer.forEach((node) => appendNode(output, node))
  }
  return output
}

const legacyInlineMathCommandPattern = /\\(?:alpha|beta|gamma|delta|epsilon|theta|lambda|mu|pi|sigma|phi|omega|frac|sqrt|sum|prod|int|lim|log|sin|cos|tan|mathbf|mathrm|mathcal|text|left|right|cdot|times|leq?|geq?|neq|approx|in|to)\b/
const legacyEscapedScriptPattern = /[\p{L}\p{N})\]}]\\[_^](?:\{[^{}\r\n]+\}|[\p{L}\p{N}])/u
const compactSymbolicEquationPattern = /^[A-Za-z](?:[_^](?:\{[^{}\r\n]+\}|[A-Za-z0-9]))?(?:[=+\-*/<>][A-Za-z0-9.]+(?:[_^](?:\{[^{}\r\n]+\}|[A-Za-z0-9]))?)+$/

/**
 * Some existing notes use backticks as a visual inline-formula wrapper and
 * escape TeX scripts for Markdown, for example `d\_k=d\_v=128`. Keep normal
 * inline code untouched, but promote unambiguous legacy formula shapes to
 * inlineMath so they travel through the same KaTeX pipeline as `$...$`.
 */
function legacyInlineCodeFormula(value: string): string | null {
  const trimmed = value.trim()
  if (!trimmed || /[\r\n]/.test(trimmed)) return null

  let formula = trimmed
  let explicitlyDelimited = false
  const dollarDelimited = /^\$(?!\$)([\s\S]+)\$$/.exec(formula)
  const parenDelimited = /^\\\(([\s\S]+)\\\)$/.exec(formula)
  if (dollarDelimited || parenDelimited) {
    formula = (dollarDelimited?.[1] ?? parenDelimited?.[1] ?? '').trim()
    explicitlyDelimited = true
  }

  const hasEscapedScript = legacyEscapedScriptPattern.test(formula)
  const normalized = hasEscapedScript
    ? formula.replace(/\\([_^])(?=\{|[\p{L}\p{N}])/gu, '$1')
    : formula
  const looksMathematical = explicitlyDelimited
    || legacyInlineMathCommandPattern.test(normalized)
    || (hasEscapedScript && /(?:[=+\-*/<>]|[≤≥≈≠∈→])/.test(normalized))
    || compactSymbolicEquationPattern.test(normalized)

  return looksMathematical && normalized ? normalized : null
}

function transformLegacyInlineCodeMath(node: MdastNode) {
  if (node.type !== 'inlineCode') return
  const formula = legacyInlineCodeFormula(node.value ?? '')
  if (!formula) return
  node.type = 'inlineMath'
  node.value = formula
  node.data = {
    hName: 'code',
    hProperties: { className: ['language-math', 'math-inline'] },
    hChildren: [{ type: 'text', value: formula }],
  }
}

function transformBlockReference(node: MdastNode) {
  if (node.type !== 'paragraph' || !node.children?.length) return
  const last = node.children[node.children.length - 1]
  if (last.type !== 'text') return
  const match = /(?:^|\s)\^([a-z\d-]+)\s*$/i.exec(last.value ?? '')
  if (!match) return
  last.value = (last.value ?? '').slice(0, match.index).trimEnd()
  node.data ??= {}
  node.data.hProperties = {
    ...node.data.hProperties,
    dataBlockAnchor: `^${match[1]}`,
  }
}

function transformMdast(tree: MdastNode, options: MarkdownRenderOptions, source: string) {
  function visit(node: MdastNode) {
    transformLegacyInlineCodeMath(node)
    node.children?.forEach(visit)
    if (transformCallout(node)) return
    if (node.children && inlineParentTypes.has(node.type) && node.type !== 'link') {
      if (node.type !== 'strong') {
        node.children = transformCjkStrong(node.children, source)
      }
      node.children = transformObsidianInline(node.children, options)
    }
    transformBlockReference(node)
    if (node.type === 'image' && node.url) {
      node.data ??= {}
      const isEmbed = typeof node.data.hProperties?.dataObsidianEmbed === 'string'
      node.data.hProperties = {
        ...node.data.hProperties,
        ...(!isEmbed ? { dataOriginalSrc: node.url } : {}),
        decoding: 'async',
        loading: 'lazy',
      }
    }
  }
  visit(tree)
}

function mdastSemanticLabel(node: MdastNode): string {
  const parts: string[] = []
  function collect(current: MdastNode) {
    if (current.type === 'inlineMath' || current.type === 'math') {
      const value = (current.value ?? '').trim()
      if (value) parts.push(` ${value} `)
      return
    }
    if (current.type === 'image') {
      if (current.alt) parts.push(current.alt)
      return
    }
    if (typeof current.value === 'string') parts.push(current.value)
    current.children?.forEach(collect)
  }
  collect(node)
  return parts.join('').replace(/\s+/g, ' ').trim()
}

function collectHeadings(tree: MdastNode, documentKey: string): MarkdownHeading[] {
  const headings: MarkdownHeading[] = []
  const used = new Map<string, number>()
  walkMdast(tree, (node) => {
    if (node.type !== 'heading' || !node.depth) return
    const label = mdastSemanticLabel(node)
    const base = normalizeHeadingAnchor(label)
    const count = used.get(base) ?? 0
    used.set(base, count + 1)
    const anchor = count ? `${base}-${count}` : base
    headings.push({
      id: `md-${markdownDocumentHash(documentKey)}-${anchor}`,
      anchor,
      label,
      depth: node.depth,
    })
  })
  return headings
}

const sanitizeSchema: SanitizeSchema = {
  ...defaultSchema,
  tagNames: [...(defaultSchema.tagNames ?? []), 'mark'],
  attributes: {
    ...defaultSchema.attributes,
    a: [
      ...(defaultSchema.attributes?.a ?? []),
      ['className', 'internal-link', 'internal-embed'],
      'dataWikiTarget',
      'dataWikiEmbed',
    ],
    details: [
      ...(defaultSchema.attributes?.details ?? []),
      ['className', 'callout', /^callout-/],
    ],
    div: [
      ...(defaultSchema.attributes?.div ?? []),
      ['className', 'callout', 'callout-title', 'callout-content', /^callout-/],
    ],
    summary: [
      ...(defaultSchema.attributes?.summary ?? []),
      ['className', 'callout-title'],
    ],
    img: [
      ...(defaultSchema.attributes?.img ?? []),
      'alt',
      'title',
      'width',
      'height',
      'decoding',
      'loading',
      'dataObsidianEmbed',
      'dataOriginalSrc',
    ],
    p: [
      ...(defaultSchema.attributes?.p ?? []),
      'dataBlockAnchor',
    ],
  },
}

function hastText(value: string): HastText {
  return { type: 'text', value }
}

function element(tagName: string, className: string[], children: ElementContent[]): Element {
  return { type: 'element', tagName, properties: { className }, children }
}

function textContent(node: ElementContent): string {
  if (node.type === 'text') return node.value
  if (node.type === 'element') return node.children.map(textContent).join('')
  return ''
}

function languageOf(code: Element): string {
  const classes = Array.isArray(code.properties.className) ? code.properties.className : []
  const languageClass = classes.find((name) => typeof name === 'string' && name.startsWith('language-'))
  return typeof languageClass === 'string' ? languageClass.slice('language-'.length).toLowerCase() : ''
}

function transformHast(
  tree: HastRoot,
  headings: MarkdownHeading[],
  options: MarkdownRenderOptions,
) {
  let headingIndex = 0

  function visitChildren(parent: HastRoot | Element) {
    for (let index = 0; index < parent.children.length; index += 1) {
      const child = parent.children[index]
      if (child.type !== 'element') continue

      if (/^h[1-6]$/.test(child.tagName)) {
        const heading = headings[headingIndex]
        headingIndex += 1
        if (heading) {
          child.properties.id = heading.id
          child.properties.dataAnchor = heading.anchor
          child.properties.dataHeadingLabel = heading.label
        }
      }

      if (child.tagName === 'img') {
        const source = typeof child.properties.src === 'string' ? child.properties.src : ''
        const isEmbed = typeof child.properties.dataObsidianEmbed === 'string'
        if (isEmbed) {
          const target = String(child.properties.dataObsidianEmbed)
          child.properties.src = options.resolveEmbed?.(target)
            ?? resolveContextEmbed(target, options.resourceContext)
            ?? source
        }
        if (!isEmbed && source && isLocalHref(source)) {
          child.properties.src = options.resolveImage?.(source)
            ?? resolveContextImage(source, options.resourceContext)
            ?? source
        }
        child.properties.decoding = 'async'
        child.properties.loading = 'lazy'
      }

      if (child.tagName === 'a' && typeof child.properties.dataWikiTarget === 'string') {
        child.properties.className = [
          'internal-link',
          ...(child.properties.dataWikiEmbed ? ['internal-embed'] : []),
        ]
      }

      if (typeof child.properties.dataBlockAnchor === 'string') {
        const anchor = child.properties.dataBlockAnchor
        child.properties.id = `md-${markdownDocumentHash(options.documentKey ?? 'document')}-block-${anchor.slice(1)}`
      }

      if (child.tagName === 'table') {
        parent.children[index] = {
          type: 'element',
          tagName: 'div',
          properties: {
            className: ['table-scroll'],
            role: 'region',
            ariaLabel: '表格',
          },
          children: [child],
        }
        visitChildren(child)
        continue
      }

      if (child.tagName === 'pre') {
        const code = child.children.find((node): node is Element => node.type === 'element' && node.tagName === 'code')
        if (code) {
          const classes = Array.isArray(code.properties.className) ? code.properties.className : []
          if (
            classes.includes('math-display')
            || classes.includes('math-inline')
            || languageOf(code) === 'math'
          ) {
            visitChildren(child)
            continue
          }
          const raw = textContent(code)
          const language = languageOf(code)
          if (language === 'mermaid') {
            parent.children[index] = {
              type: 'element',
              tagName: 'div',
              properties: { className: ['mermaid'], dataRaw: raw },
              children: [hastText(raw)],
            }
          } else {
            const lines = raw.endsWith('\n') ? raw.slice(0, -1).split('\n') : raw.split('\n')
            const className = ['hljs', ...(language ? [`language-${language}`] : [])]
            code.properties.className = className
            parent.children[index] = element('div', ['code-block'], [
              element('pre', ['code-gutter'], [hastText(lines.map((_line, line) => line + 1).join('\n'))]),
              element('pre', ['code-content'], [code]),
            ])
          }
          continue
        }
      }

      visitChildren(child)
    }
  }

  visitChildren(tree)
}

/**
 * Render one Markdown document through the shared, deterministic parsing core.
 * DOM-only enhancements (highlight.js and Mermaid) intentionally remain lazy.
 */
export function renderMarkdownDocument(
  source: string,
  options: MarkdownRenderOptions = {},
): RenderedMarkdown {
  const normalized = padCjkStrongInText(
    normalizeAlternativeMath(stripObsidianComments(normalizeDisplayMath(source))),
  )
  const headings: MarkdownHeading[] = []
  const diagnostics: MarkdownDiagnostic[] = []

  const processor = unified()
    .use(remarkParse)
    .use(remarkFrontmatter, ['yaml', 'toml'])
    .use(remarkGfm)
    .use(remarkMath)
    .use(() => (tree) => {
      stripCjkStrongPadding(tree as MdastNode)
      restoreCurrencyPairs(tree as MdastNode, normalized)
      transformMdast(tree as MdastNode, options, normalized)
      headings.push(...collectHeadings(tree as MdastNode, options.documentKey ?? 'document'))
    })
    .use(remarkRehype, { allowDangerousHtml: true, clobberPrefix: '' })
    .use(rehypeRaw)
    .use(rehypeSanitize, sanitizeSchema)
    .use(() => (tree) => transformHast(tree as HastRoot, headings, options))
    .use(rehypeKatex, {
      strict: 'warn',
      trust: false,
      macros: {},
      maxExpand: 1000,
      maxSize: 100,
    })
    .use(rehypeStringify)

  try {
    const file = processor.processSync(normalized)
    diagnostics.push(...file.messages.map((message) => ({
      kind: message.source === 'rehype-katex' ? 'math' as const : 'parse' as const,
      message: message.reason,
      source: message.source || undefined,
    })))
    return {
      html: String(file),
      headings,
      diagnostics,
    }
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    diagnostics.push({ kind: 'parse', message })
    return {
      html: `<pre class="markdown-render-error">${source
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')}</pre>`,
      headings: [],
      diagnostics,
    }
  }
}
