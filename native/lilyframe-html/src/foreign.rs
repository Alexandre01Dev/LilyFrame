//! SVG's and MathML's names as their DOM has them: the tokenizer gives them in lower case (HTML §13.2.6.5, "adjust SVG
//! attributes", "adjust foreign attributes").

/// SVG's camel-cased element names, by the lower-case one.
const SVG_TAGS: &[(&str, &str)] = &[
    ("altglyph", "altGlyph"), ("altglyphdef", "altGlyphDef"), ("altglyphitem", "altGlyphItem"), ("animatecolor", "animateColor"),
    ("animatemotion", "animateMotion"), ("animatetransform", "animateTransform"), ("clippath", "clipPath"), ("feblend", "feBlend"),
    ("fecolormatrix", "feColorMatrix"), ("fecomponenttransfer", "feComponentTransfer"), ("fecomposite", "feComposite"),
    ("feconvolvematrix", "feConvolveMatrix"), ("fediffuselighting", "feDiffuseLighting"), ("fedisplacementmap", "feDisplacementMap"),
    ("fedistantlight", "feDistantLight"), ("fedropshadow", "feDropShadow"), ("feflood", "feFlood"), ("fefunca", "feFuncA"),
    ("fefuncb", "feFuncB"), ("fefuncg", "feFuncG"), ("fefuncr", "feFuncR"), ("fegaussianblur", "feGaussianBlur"), ("feimage", "feImage"),
    ("femerge", "feMerge"), ("femergenode", "feMergeNode"), ("femorphology", "feMorphology"), ("feoffset", "feOffset"),
    ("fepointlight", "fePointLight"), ("fespecularlighting", "feSpecularLighting"), ("fespotlight", "feSpotLight"), ("fetile", "feTile"),
    ("feturbulence", "feTurbulence"), ("foreignobject", "foreignObject"), ("glyphref", "glyphRef"), ("lineargradient", "linearGradient"),
    ("radialgradient", "radialGradient"), ("textpath", "textPath"),
];

/// SVG's camel-cased attribute names, by the lower-case one.
const SVG_ATTRIBUTES: &[(&str, &str)] = &[
    ("attributename", "attributeName"), ("attributetype", "attributeType"), ("basefrequency", "baseFrequency"), ("baseprofile", "baseProfile"),
    ("calcmode", "calcMode"), ("clippathunits", "clipPathUnits"), ("diffuseconstant", "diffuseConstant"), ("edgemode", "edgeMode"),
    ("filterunits", "filterUnits"), ("glyphref", "glyphRef"), ("gradienttransform", "gradientTransform"), ("gradientunits", "gradientUnits"),
    ("kernelmatrix", "kernelMatrix"), ("kernelunitlength", "kernelUnitLength"), ("keypoints", "keyPoints"), ("keysplines", "keySplines"),
    ("keytimes", "keyTimes"), ("lengthadjust", "lengthAdjust"), ("limitingconeangle", "limitingConeAngle"), ("markerheight", "markerHeight"),
    ("markerunits", "markerUnits"), ("markerwidth", "markerWidth"), ("maskcontentunits", "maskContentUnits"), ("maskunits", "maskUnits"),
    ("numoctaves", "numOctaves"), ("pathlength", "pathLength"), ("patterncontentunits", "patternContentUnits"), ("patterntransform", "patternTransform"),
    ("patternunits", "patternUnits"), ("pointsatx", "pointsAtX"), ("pointsaty", "pointsAtY"), ("pointsatz", "pointsAtZ"), ("preservealpha", "preserveAlpha"),
    ("preserveaspectratio", "preserveAspectRatio"), ("primitiveunits", "primitiveUnits"), ("refx", "refX"), ("refy", "refY"),
    ("repeatcount", "repeatCount"), ("repeatdur", "repeatDur"), ("requiredextensions", "requiredExtensions"), ("requiredfeatures", "requiredFeatures"),
    ("specularconstant", "specularConstant"), ("specularexponent", "specularExponent"), ("spreadmethod", "spreadMethod"), ("startoffset", "startOffset"),
    ("stddeviation", "stdDeviation"), ("stitchtiles", "stitchTiles"), ("surfacescale", "surfaceScale"), ("systemlanguage", "systemLanguage"),
    ("tablevalues", "tableValues"), ("targetx", "targetX"), ("targety", "targetY"), ("textlength", "textLength"), ("viewbox", "viewBox"),
    ("viewtarget", "viewTarget"), ("xchannelselector", "xChannelSelector"), ("ychannelselector", "yChannelSelector"), ("zoomandpan", "zoomAndPan"),
];

fn adjusted<'a>(table: &[(&str, &'static str)], name: &'a str) -> &'a str {
    table.binary_search_by(|(lower, _)| (*lower).cmp(name)).map_or(name, |at| table[at].1)
}

/// An SVG element's name as the DOM has it.
pub fn svg_tag_name(name: &str) -> &str {
    adjusted(SVG_TAGS, name)
}

/// The namespace of an attribute of a foreign element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeNamespace {
    None,
    XLink,
    Xml,
    Xmlns,
}

/// An element's attribute as the DOM has it: its namespace, its prefix and its local name. (An HTML element's are in none,
/// whatever their names.)
pub fn attribute(namespace: super::Namespace, name: &str) -> (AttributeNamespace, &'static str, &str) {
    match name {
        _ if namespace == super::Namespace::Html => (AttributeNamespace::None, "", name),
        "xlink:actuate" | "xlink:arcrole" | "xlink:href" | "xlink:role" | "xlink:show" | "xlink:title" | "xlink:type" => {
            (AttributeNamespace::XLink, "xlink", &name[6..])
        }
        "xml:lang" | "xml:space" => (AttributeNamespace::Xml, "xml", &name[4..]),
        "xmlns" => (AttributeNamespace::Xmlns, "", name),
        "xmlns:xlink" => (AttributeNamespace::Xmlns, "xmlns", "xlink"),
        "definitionurl" if namespace == super::Namespace::MathMl => (AttributeNamespace::None, "", "definitionURL"),
        _ if namespace == super::Namespace::Svg => (AttributeNamespace::None, "", adjusted(SVG_ATTRIBUTES, name)),
        _ => (AttributeNamespace::None, "", name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_sorted_and_differ_by_case_alone() {
        for table in [SVG_TAGS, SVG_ATTRIBUTES] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
            assert!(table.iter().all(|(lower, name)| name.to_ascii_lowercase() == *lower && lower != name));
        }
        assert_eq!((svg_tag_name("foreignobject"), svg_tag_name("rect")), ("foreignObject", "rect"));
    }
}
