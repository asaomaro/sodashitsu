import createDOMPurify from 'dompurify';
import { ProtocolError } from '../protocol';

const tags = new Set(('a abbr b blockquote br button caption code col colgroup dd del details div dl dt em fieldset figcaption figure form h1 h2 h3 h4 h5 h6 hr i img input kbd label legend li mark ol optgroup option p pre s samp section select small span strong sub summary sup table tbody td textarea tfoot th thead time tr u ul').split(' '));
const attributes = new Set(('alt checked class colspan disabled for height id label max maxlength min minlength multiple name open placeholder readonly required role rows rowspan scope selected size step title type value width wrap aria-label aria-describedby aria-labelledby aria-hidden').split(' '));
const inputTypes = new Set(['text', 'number', 'checkbox', 'radio', 'range', 'email', 'url', 'search', 'tel', 'date', 'time', 'color', 'hidden']);
const htmlNamespace = 'http://www.w3.org/1999/xhtml';
const size = /^(?:0|(?:[0-9]{1,3}(?:\.[0-9]{1,2})?)(?:px|em|rem|%))$/;
const color = /^(?:#[a-f0-9]{3,8}|[a-z]{1,24}|rgba?\([0-9.,%\s]+\))$/i;
const enumCSS: Record<string, RegExp> = {
  'text-align': /^(?:left|right|center|justify|start|end)$/,
  'font-weight': /^(?:normal|bold|[1-9]00)$/,
  'font-style': /^(?:normal|italic|oblique)$/,
  'white-space': /^(?:normal|pre|pre-wrap|pre-line|break-spaces)$/,
  'text-decoration-line': /^(?:none|underline|line-through|overline)$/,
  'display': /^(?:block|inline|inline-block|flex|grid|table|table-row|table-cell|none)$/,
  'flex-direction': /^(?:row|column|row-reverse|column-reverse)$/,
  'flex-wrap': /^(?:nowrap|wrap|wrap-reverse)$/,
  'align-items': /^(?:start|end|center|stretch|baseline)$/,
  'justify-content': /^(?:start|end|center|space-between|space-around|space-evenly)$/,
};
/** A small positive CSS grammar: no URLs, variables, imports, animation or positioning. */
export function safeStyle(document: Document, raw: string): string {
  const parsed = document.createElement('span').style;
  parsed.cssText = raw;
  const result = document.createElement('span').style;
  for (const property of Array.from(parsed)) {
    const value = parsed.getPropertyValue(property).trim();
    const allowed = enumCSS[property]?.test(value)
      || (['color', 'background-color', 'border-color'].includes(property) && color.test(value))
      || (/^(?:width|height|min-width|max-width|min-height|max-height|font-size|gap|row-gap|column-gap|border-width|border-radius|(?:margin|padding)(?:-(?:top|right|bottom|left))?)$/.test(property)
        && value.split(/\s+/).length <= 4 && value.split(/\s+/).every(part => size.test(part)));
    if (allowed) result.setProperty(property, value);
  }
  return result.cssText;
}

/** HTML profile first; narrow the resulting inert DOM without serializing/reparsing markup. */
export function sanitize(window: Window, markup: string): DocumentFragment {
  const document = window.document;
  const purifier = createDOMPurify(window as unknown as Parameters<typeof createDOMPurify>[0]);
  // Preserve literal field keys (including "name"/"submit") without disabling DOMPurify's
  // DOM-clobbering checks globally. Only surviving ordinary controls regain a name.
  const fieldNames = new WeakMap<Node, string>();
  const realm = window as Window & typeof globalThis;
  const getAttribute = realm.Element.prototype.getAttribute;
  const removeAttribute = realm.Element.prototype.removeAttribute;
  const querySelectorAll = realm.Element.prototype.querySelectorAll;
  purifier.addHook('beforeSanitizeElements', node => {
    if (!(node instanceof realm.HTMLFormElement)) return;
    // Remove control-name proxies before DOMPurify examines a form's DOM methods.
    // The prototype calls work even when e.g. "attributes"/"getAttribute" is shadowed.
    const controls = querySelectorAll.call(node, 'input[name],select[name],textarea[name],button[name]');
    for (const control of controls) {
      const name = getAttribute.call(control, 'name');
      if (name !== null) { fieldNames.set(control, name); removeAttribute.call(control, 'name'); }
    }
  });
  purifier.addHook('uponSanitizeAttribute', (node, attribute) => {
    if (attribute.attrName === 'name' && ['input', 'select', 'textarea', 'button'].includes(node.localName)) fieldNames.set(node, attribute.attrValue);
  });
  const fragment = purifier.sanitize(markup, {
    USE_PROFILES: { html: true }, RETURN_DOM_FRAGMENT: true, ALLOW_DATA_ATTR: false,
    ADD_ATTR: ['data-soda-action'],
    FORBID_TAGS: ['style', 'script', 'iframe', 'object', 'embed', 'meta', 'base', 'link', 'template'],
    FORBID_ATTR: ['autofocus', 'action', 'formaction', 'form', 'srcset', 'target', 'download', 'ping', 'is'],
  });
  let count = 0;
  const restoreNames: { element: Element; name: string }[] = [];
  const stack = Array.from(fragment.childNodes, node => ({ node, depth: 1 }));
  while (stack.length) {
    const { node, depth } = stack.pop()!;
    if (++count > 10000 || depth > 64) throw new ProtocolError();
    if (node.nodeType === 3) continue;
    if (node.nodeType !== 1) { node.parentNode?.removeChild(node); continue; }
    const element = node as Element;
    if (element.namespaceURI !== htmlNamespace || !tags.has(element.localName)) { element.remove(); continue; }
    for (const attribute of Array.from(element.attributes)) {
      const name = attribute.name, value = attribute.value;
      if (name === 'style') {
        const clean = safeStyle(document, value);
        if (clean) element.setAttribute('style', clean); else element.removeAttribute(name);
      } else if (name === 'href' && element.localName === 'a' && /^#[A-Za-z0-9_-]{1,128}$/.test(value)) {
        // Local references only; the trusted click handler also prevents navigation.
      } else if (name === 'src' && element.localName === 'img' && /^data:image\/(?:png|gif|jpeg|webp);base64,[A-Za-z0-9+/]*={0,2}$/.test(value)) {
        // SVG/HTML and remote resources are deliberately absent.
      } else if (name === 'data-soda-action' && ['form', 'button'].includes(element.localName) && /^[A-Za-z0-9_.:-]{1,64}$/.test(value)) {
        // Explicit action only, never arbitrary data attributes or handlers.
      } else if (!attributes.has(name) || attribute.namespaceURI !== null) element.removeAttribute(name);
    }
    if (element.localName === 'input' && !inputTypes.has((element.getAttribute('type') ?? 'text').toLowerCase())) element.setAttribute('type', 'text');
    if (element.localName === 'button' && !['button', 'submit', 'reset'].includes(element.getAttribute('type') ?? 'submit')) element.setAttribute('type', 'button');
    const name = fieldNames.get(element);
    if (name !== undefined) restoreNames.push({ element, name });
    for (const child of Array.from(node.childNodes)) stack.push({ node: child, depth: depth + 1 });
  }
  // This changes only literal attribute data; never reparse the inspected DOM.
  for (const { element, name } of restoreNames) element.setAttribute('name', name);
  return fragment;
}
