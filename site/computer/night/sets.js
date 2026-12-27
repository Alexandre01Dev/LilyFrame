// Where things stand in each set, in centimetres (the water is y = 0): read by the page, and by source/trace.js, which draws the sets.
// frame: the size the set was composed for, in pixels; focal, middle, lean: the camera (lean: degrees, downwards); lamp: the picture that shines
const RAD = Math.PI / 180
export const axes = turn => ({ x: [Math.cos(turn * RAD), 0, -Math.sin(turn * RAD)], z: [Math.sin(turn * RAD), 0, Math.cos(turn * RAD)] })

/** An open-air cinema on the pond: a cloth laced in a wooden frame, on two posts; a cassette on the planks, a lantern beside it. */
export const cinema = {
  files: 'motion/set/', sharp: true,
  views: {
    wide: { frame: [1440, 1000], eye: [0, 24, 0], focal: 1650, middle: [720, 395], lamp: { at: [24.6, 27.4, -153], turn: -7, half: [33.6, 18.9] }, plane: -150, top: 64,
      deck: { at: [1.5, 5.2, -116], turn: 5, rows: 8, half: 66 }, tape: { at: [-8.2, 5.2, -88], turn: -12 }, lantern: [-22.5, 5.2, -77], pads: [[27, -92, 9.5, 2.2], [39, -104, 7, .4], [15.5, -101, 6, 4.1], [46, -86, 8, 5.2], [-20, -146, 7.5, 1.2], [34, -76, 6.5, 3.3]], flower: [29.5, -95.5, 7.4], bud: [44, -84] },
    tall: { frame: [780, 1040], eye: [0, 24, 0], focal: 1480, middle: [390, 285], lamp: { at: [0, 27.4, -152], turn: -4, half: [33.6, 18.9] }, plane: -150, top: 64,
      deck: { at: [3, 5.2, -112], turn: 4, rows: 8, half: 66 }, tape: { at: [-5.6, 5.2, -80], turn: -9 }, lantern: [-16, 5.2, -74], pads: [[15, -88, 7.5, 2.2], [22, -99, 6, .4], [8.5, -72, 6, 4.1], [19, -70, 5, 5.2], [-34, -140, 7, 1.2]], flower: [16.5, -90.5, 6.4], bud: [21, -71] },
  },
}
/** The computer of the top of the page, seen from the other side of the water. */
export const far = {
  files: 'page/far/',
  views: {
    wide: { frame: [1440, 860], eye: [0, 46, 0], focal: 2150, middle: [720, 262], lamp: { at: [57.5, 21.6, -452.6], turn: -13, half: [18, 10.5] }, plane: -450, top: 60, home: [57.5, 6.9, -450], pads: [[-46, -170, 9, .4], [-33, -156, 11, 2.2], [-58, -190, 8, 4.1], [30, -140, 10, 1.1], [44, -150, 8, 3.7], [12, -300, 9, 2.6], [22, -316, 7, 5.1]], flower: [-35, -160, 8.4], bud: [41, -146] },
    tall: { frame: [780, 900], eye: [0, 46, 0], focal: 1760, middle: [390, 235], lamp: { at: [4, 21.6, -372.6], turn: -11, half: [18, 10.5] }, plane: -370, top: 60, home: [4, 6.9, -370], pads: [[-20, -150, 9, .4], [-28, -168, 8, 2.2], [24, -140, 9, 1.1], [31, -160, 7, 3.7], [-6, -128, 7, 5.2]], flower: [-22, -153, 7.6], bud: [22, -137] },
  },
}
/** What came in its box: the manual, a disk, the card one sends back. Three small lights that go to the one that is chosen. */
export const box = {
  files: 'page/box/',
  views: {
    wide: { frame: [1440, 900], eye: [0, 74, 0], focal: 1560, middle: [720, 420], lean: 39, lamp: { at: [96, 30, -118], turn: -62, half: [18, 10.5] }, plane: -130, top: 40,
      deck: { at: [92, 5.2, -99], turn: 0, rows: 9, half: 92 }, manual: [-30.5, -73, -9], disk: [0.5, -70, 7], card: [30.5, -71, -6], pads: [[-34, -118, 9, .4], [-18, -127, 7, 2.2], [-50, -128, 8, 4.1], [24, -121, 8, 1.1]], flower: [-36, -121, 7], bud: [26, -118] },
    tall: { frame: [780, 1240], eye: [0, 96, 0], focal: 1250, middle: [390, 560], lean: 52, lamp: { at: [66, 32, -96], turn: -58, half: [18, 10.5] }, plane: -130, top: 40,
      deck: { at: [70, 5.2, -100], turn: 0, rows: 10, half: 92 }, manual: [-13.5, -80, -8], disk: [13, -62, 8], card: [-9, -46, -7], pads: [[-14, -116, 8, .4], [10, -122, 7, 2.2]], flower: [-15, -118, 6.4], bud: [12, -120] },
  },
}
