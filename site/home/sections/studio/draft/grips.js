// What can be pulled by hand on an element of the page, and what each pull writes in the files.
import { setting, tokens } from './project.js'

const px = (v, T) => parseFloat(T[v] ?? v) || 0, unit = v => v ? `${v}px` : '0'
const sides = v => { const [a, b = a, c = a, d = b] = v.split(' '); return [a, b, c, d] } // top, right, bottom, left
const short = ([a, b, c, d]) => d !== b ? `${a} ${b} ${c} ${d}` : c !== a ? `${a} ${b} ${c}` : a !== b ? `${a} ${b}` : a
export const LIMITS = { pad: [0, 220, 4], radius: [0, 60, 2], size: [40, 520, 4], width: [120, 1130, 10] } // least, most, step

export function grips(files, style, phone) {
  const T = tokens(files), value = name => setting(files, style, name, phone), list = [], padding = value('padding')
  if (padding) sides(padding).forEach((s, side) => list.push({ is: 'pad', side, value: px(s, T) }))
  if (value('background') && style !== 'page') list.push({ is: 'radius', value: px(value('radius') ?? '0', T) })
  if (style === 'wheel') list.push({ is: 'size', value: px(value('width'), T) })
  if (style === 'title' || style === 'lead') list.push({ is: 'width', value: px(value('max-width') ?? '1130px', T) })
  return list
}
/** The operations that give a grip another value. On the phone's page, only the phone's own setting changes. */
export function pulled(files, style, phone, grip, value, both) {
  const op = (name, value) => ({ kind: 'style', style, at: phone ? '@mobile' : '', name, value })
  if (grip.is === 'pad') { const s = sides(setting(files, style, 'padding', phone)); s[grip.side] = unit(value); if (both) s[(grip.side + 2) % 4] = unit(value); return [op('padding', short(s))] }
  return grip.is === 'size' ? [op('width', unit(value)), op('height', unit(value))] : [op(grip.is === 'radius' ? 'radius' : 'max-width', unit(value))]
}
export const stepped = (is, v) => { const [least, most, step] = LIMITS[is]; return Math.max(least, Math.min(most, Math.floor((Math.round(v) + step / 2) / step) * step)) }
