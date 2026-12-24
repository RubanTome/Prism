import type { Attachment } from "svelte/attachments";

const SVG = "http://www.w3.org/2000/svg";
let count = 0;

interface Options {
  /** Width of the curved edge, in pixels. */
  bezel?: number;
  /** How far the edge bends what is behind it, in pixels. */
  strength?: number;
  /** Frosting of the backdrop, in pixels. */
  blur?: number;
}

/**
 * Turns an element into a slab of glass: its rounded edge bends the backdrop,
 * and bends red, green and blue by different amounts, as a real prism does.
 */
export function glass({ bezel = 22, strength = 46, blur = 6 }: Options = {}): Attachment<HTMLElement> {
  return (element) => {
    const id = `glass-${++count}`;
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("style", "position:fixed;width:0;height:0;pointer-events:none");
    document.body.append(svg);

    const update = () => {
      const width = element.offsetWidth;
      const height = element.offsetHeight;
      if (!width || !height) return;
      const radius = parseFloat(getComputedStyle(element).borderTopLeftRadius) || 0;
      const map = displacementMap(width, height, Math.min(radius, width / 2, height / 2), bezel);
      const bend = (scale: number, channel: string, matrix: string) => `
        <feDisplacementMap in="soft" in2="map" scale="${scale}" xChannelSelector="R" yChannelSelector="G" result="d${channel}"/>
        <feColorMatrix in="d${channel}" values="${matrix}" result="${channel}"/>`;
      svg.innerHTML = `
        <filter id="${id}" x="0" y="0" width="${width}" height="${height}"
          filterUnits="userSpaceOnUse" primitiveUnits="userSpaceOnUse" color-interpolation-filters="sRGB">
          <feImage href="${map}" x="0" y="0" width="${width}" height="${height}" preserveAspectRatio="none" result="map"/>
          <feGaussianBlur in="SourceGraphic" stdDeviation="${blur}" edgeMode="duplicate" result="soft"/>
          ${bend(strength, "r", "1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0")}
          ${bend(strength * 1.25, "g", "0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0")}
          ${bend(strength * 1.5, "b", "0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0")}
          <feBlend in="r" in2="g" mode="screen" result="rg"/>
          <feBlend in="rg" in2="b" mode="screen"/>
        </filter>`;
      element.style.backdropFilter = `url(#${id}) saturate(1.35)`;
    };

    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => {
      observer.disconnect();
      svg.remove();
    };
  };
}

/** Encodes the direction of the bend in red (x) and green (y); 128 means none. */
function displacementMap(width: number, height: number, radius: number, bezel: number): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const image = context.createImageData(width, height);
  const { data } = image;
  const halfWidth = width / 2;
  const halfHeight = height / 2;

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const px = x + 0.5 - halfWidth;
      const py = y + 0.5 - halfHeight;
      // Signed distance to a rounded rectangle, and the direction to its edge.
      const qx = Math.abs(px) - halfWidth + radius;
      const qy = Math.abs(py) - halfHeight + radius;
      const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
      const depth = radius - outside - Math.min(Math.max(qx, qy), 0);
      let nx = 0;
      let ny = 0;
      if (outside > 0) {
        nx = (Math.max(qx, 0) / outside) * Math.sign(px);
        ny = (Math.max(qy, 0) / outside) * Math.sign(py);
      } else if (qx > qy) nx = Math.sign(px);
      else ny = Math.sign(py);

      const edge = Math.max(0, 1 - Math.max(depth, 0) / bezel);
      const amount = 1 - Math.sqrt(1 - edge * edge);
      const i = (y * width + x) * 4;
      data[i] = 128 - nx * amount * 127;
      data[i + 1] = 128 - ny * amount * 127;
      data[i + 2] = 128;
      data[i + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  return canvas.toDataURL();
}
