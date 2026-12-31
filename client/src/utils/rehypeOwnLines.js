// Attachments and pictures are boxes on a line of their own (dms.css), so the space or line break
// typed beside one has nothing left to do; kept (messages are pre-wrap), it would draw an empty
// line. Run before rehypeTwemoji, while every image is one of those rather than an emoji.
export function rehypeOwnLines() {
  return (tree) => tidy(tree);
}

const isImage = (node) => node?.type === 'element' && node.tagName === 'img';

function tidy(parent) {
  if (!parent.children) return;
  if (parent.children.some(isImage)) {
    parent.children = parent.children.filter((node, i, all) => {
      if (node.type !== 'text') return true;
      if (isImage(all[i - 1])) node.value = node.value.replace(/^[ \t]*\n?[ \t]*/, '');
      if (isImage(all[i + 1])) node.value = node.value.replace(/[ \t]*\n?[ \t]*$/, '');
      return node.value !== '';
    });
  }
  parent.children.forEach(tidy);
}
