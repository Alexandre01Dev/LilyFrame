// How strong a text looks: the coverage each of its pixels gets for the coverage it has, by the text's own luminance (four steps, dark
// to light). LilyFrame's tables, read off a Mac's own text (lilyframe-embed/src/paint/tables.rs); without them light letters look thin.

const TABLES = `
AAECAwQEBQYHCAkKCgsMDg8PEBEREhMUFRYXGBkaGhscHh8fICEiIyQkJScnKCkqKywuLy8vMTEyMzQ1Njc4ODo6Ozw+Pz9AQUJDRERGRkhJSUtLTE5PT1BRUlNUVVVXWFhZW1xcXl9g
YGFiY2RlZmdoaWpra2xub3BxcnN0dXZ3eHl6e3x+f39/gIGCg4WGh4iIiYqMjo+Pj5GSk5OVlpeXmZqcnJ6fn6CioqOlpaepqaqqrK+vsLCysrS0tra4uLq6vr6/v8LCxMTEx8fKysrO
zs7R0dHV1dXZ2dnZ3t7e3uPj4+Pp6enp6eny8vLy8vLy8v///////////////wACAgMEBQYHCAoLDAwNDxASEhMUFRYXGBkaGxwdHx8gIiMjJCYnKCkqKywtLy8wMjI0NDY2ODk6Ozw9
Pz9AQkJDREZGSUlKS0xNT09QUlJUVlZXWVlbW1xfX19iY2NkZmZnaWtrbG1tb3Byc3N0dnd5eXt7fH1/f4KDg4SGhomJi4uMjY+PkpOTk5SWl5mZm5ydnZ+goqOkpKanqampq62vr6+y
s7O1tra3urq7vb2/wMDDw8XHx8nJy8vNzc/P0NDT09XV19fa2tzc3N/f4uLi4+Pj5+fn6urq7e3t7fDw8PDz8/Pz9/f39/f3/Pz8/Pz8/Pz///////////////8AAQMEBQYICQoMDQ4Q
EBITFRYXGRkbHB4gICEjJCUmKCkrKy0uMDEyNDQ2Nzg6Ozw+QEBCQkRGRkhJSktMTlBQUlNVVVdYWltcXF9gYWNjZWZnaWprbG5vcHFydHV2d3l6e3x+f4CBgoSFhoeIioyMjo+QkZKT
lJWYmJqbnJyfoKGio6Wlp6ioqKusrK6vsbKztbW1t7i6u7u8vr/BwcLExcXFyMjIy8zMzs/P0dHR1NXV19fY2dna2tzc39/f3+Hh5OTl5efn6Ojp6ens7O7u7u/v7/Hx8fLy8vX19fX3
9/f3+Pj4+Pr6+vr6+vz8/Pz8/Pz8////////////////AAIDBQgICgwPEBETFBUXGRscHyAhIiQmKCoqLC4wMTM0Njc5Ozw9QEFCREZHSEpLTVBQUlNVV1dZWlxdX2BiY2VmaGlrbG5v
cHFzdHV3eHp7fH5/gIKDhIaHiIqLjI6QkZKTlZaXmJmbnJ2en6Cio6Slp6ipqqusrq+vsbKztLa3uLm6u7y9vr6/v8LDxMXGx8jIycrMzc7Oz8/R0tLT1dbW19jZ2drb293e3t/f3+Di
4uTk5ebm5+fo6Onp6+vs7O3t7u7v7/Dw8vLy8/P09PT19fX39/f39/f5+fn5+vr6+vv7+/v9/f39/f3+/v7+/v7+/v///////////////w==`;

/** The four of them in a texture, 256 by 4. */
export function weights(gl) {
  const texture = gl.createTexture();
  gl.activeTexture(gl.TEXTURE7);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.R8, 256, 4);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 256, 4, gl.RED, gl.UNSIGNED_BYTE, Uint8Array.from(atob(TABLES), c => c.charCodeAt(0)));
  for (const name of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, name, gl.NEAREST);
  return texture;
}
