//! What to read from the tiles: layers and classes of the OpenMapTiles
//! schema, by rule or by preset name.

use crate::Error;

/// Not a tile layer: each tile's square less its sea (`water`, class `ocean`).
pub const LAND: &str = "land";

/// Named selections, as rules: `layer:class,class` or `layer:*`. A name in a
/// rule picks a class or a subclass: `landcover:park` is the parks among
/// landcover `grass`; `landcover:grass/grass` is that subclass of that class
/// only. A name after `!` is left out: `park:!historic` is every class but
/// that one.
pub const PRESETS: &[(&str, &str)] = &[
    ("water", "water:ocean,lake,river,dock waterway:river,canal,stream"),
    ("ocean", "water:ocean"),
    ("lakes", "water:lake"),
    ("rivers", "water:river waterway:river,stream"),
    ("land", LAND),
    ("forest", "landcover:wood"),
    ("glacier", "landcover:ice"),
    ("wetland", "landcover:wetland"),
    ("sand", "landcover:sand"),
    ("rock", "landcover:rock"),
    ("grass", "landcover:grass"),
    ("farmland", "landcover:farmland"),
    // The park layer is every protected area, its class the protection's own
    // title: the green ones cannot be listed (Naturschutzgebiet, State Park…),
    // so the parks are all of it but the places kept for their history (a
    // heritage district over city blocks, a castle).
    ("parks", "park:!historic,!historic_site,!historic_district,!world_heritage_convention"),
    ("urban", "landuse:residential,commercial,industrial,retail"),
    ("buildings", "building:*"),
    ("roads", "transportation:motorway,trunk,primary,secondary,tertiary,minor,service,busway,raceway"),
    ("paths", "transportation:path,track"),
    ("road_names", "transportation_name:*"),
    ("rail", "transportation:rail,transit"),
];

/// Features of one layer whose class or subclass is listed (no names keeps
/// them all), less those whose class or subclass is in `except`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub layer: String,
    pub classes: Vec<String>,
    pub except: Vec<String>,
}

impl Rule {
    pub fn new(layer: &str, classes: &[&str]) -> Self {
        Rule { layer: layer.into(), classes: classes.iter().map(|c| c.to_string()).collect(), except: Vec::new() }
    }

    /// Every class of `layer` but these.
    pub fn all_but(layer: &str, except: &[&str]) -> Self {
        Rule { except: except.iter().map(|c| c.to_string()).collect(), ..Rule::new(layer, &[]) }
    }

    pub fn matches(&self, layer: &str, class: &str) -> bool {
        self.keeps(layer, class, "")
    }

    /// Whether a feature of `layer` with this class and subclass passes. A
    /// name is a class or a subclass; `class/subclass` is that pair only.
    pub fn keeps(&self, layer: &str, class: &str, subclass: &str) -> bool {
        let named = |c: &String| match c.split_once('/') {
            Some((a, b)) => a == class && b == subclass,
            None => c == class || (!subclass.is_empty() && c == subclass),
        };
        self.layer == layer && (self.classes.is_empty() || self.classes.iter().any(named)) && !self.except.iter().any(named)
    }

    /// One rule keeping what either keeps (rules of one layer merge).
    fn absorb(&mut self, r: Rule) {
        let (every, r_every) = (self.classes.is_empty(), r.classes.is_empty());
        let named = |cs: &[String], c: &String| cs.contains(c);
        self.except = match (every, r_every) {
            // Left out only where both leave it out.
            (true, true) => self.except.iter().filter(|c| named(&r.except, c)).cloned().collect(),
            (true, false) => self.except.iter().filter(|c| !named(&r.classes, c)).cloned().collect(),
            (false, true) => r.except.iter().filter(|c| !named(&self.classes, c)).cloned().collect(),
            (false, false) => self.except.iter().filter(|c| named(&r.except, c)).cloned().collect(),
        };
        if every || r_every {
            self.classes.clear();
        } else {
            for c in r.classes {
                if !self.classes.contains(&c) {
                    self.classes.push(c);
                }
            }
        }
    }

    fn parse(s: &str) -> Result<Rule, Error> {
        if s == LAND {
            return Ok(Rule::new(LAND, &[]));
        }
        let (layer, classes) = s.split_once(':').ok_or_else(|| unknown(s))?;
        if layer.is_empty() {
            return Err(unknown(s));
        }
        if classes == "*" {
            return Ok(Rule::new(layer, &[]));
        }
        let names: Vec<&str> = classes.split(',').filter(|c| !c.is_empty()).collect();
        if names.is_empty() {
            return Err(Error::Input(format!("{s:?}: no classes; write {layer}:* for every feature of the layer")));
        }
        let (out, kept): (Vec<&str>, Vec<&str>) = names.into_iter().partition(|c| c.starts_with('!'));
        let out: Vec<&str> = out.iter().map(|c| &c[1..]).filter(|c| !c.is_empty()).collect();
        Ok(Rule { except: out.iter().map(|c| c.to_string()).collect(), ..Rule::new(layer, &kept) })
    }
}

fn unknown(s: &str) -> Error {
    let names: Vec<&str> = PRESETS.iter().map(|p| p.0).collect();
    Error::Input(format!("{s:?} is not a preset ({}) nor a layer:class rule", names.join(", ")))
}

/// Which features to keep. The default is water: the sea, lakes, rivers and
/// docks, and river, canal and stream centre lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    pub rules: Vec<Rule>,
    /// Keep water that is only there part of the year.
    pub intermittent: bool,
    /// Keep water that runs underground (culverts, covered channels). Roads
    /// and railways in tunnels are kept either way, with `brunnel=tunnel`.
    pub tunnels: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Filter::water(Filter::DEFAULT_AREAS, Filter::DEFAULT_LINES)
    }
}

impl Filter {
    /// Area classes of the default water (`water` layer).
    pub const DEFAULT_AREAS: &'static [&'static str] = &["ocean", "lake", "river", "dock"];
    /// Line classes of the default water (`waterway` layer).
    pub const DEFAULT_LINES: &'static [&'static str] = &["river", "canal", "stream"];

    /// Water of these area classes (`ocean`, `lake`, `river`, `dock`, `pond`,
    /// `swimming_pool`) and line classes (`river`, `canal`, `stream`,
    /// `ditch`, `drain`).
    pub fn water<A: AsRef<str>, L: AsRef<str>>(areas: &[A], lines: &[L]) -> Self {
        let rule = |layer: &str, c: Vec<String>| Rule { layer: layer.into(), classes: c, except: Vec::new() };
        let mut rules = Vec::new();
        if !areas.is_empty() {
            rules.push(rule("water", areas.iter().map(|c| c.as_ref().to_string()).collect()));
        }
        if !lines.is_empty() {
            rules.push(rule("waterway", lines.iter().map(|c| c.as_ref().to_string()).collect()));
        }
        Filter { rules, intermittent: false, tunnels: false }
    }

    /// From preset names (see [`PRESETS`]) and rules: `layer:class,class`,
    /// `layer:*` for every feature of a layer, `layer:!class` for every one
    /// but that class.
    ///
    /// ```
    /// let f = terramask::Filter::parse(&["forest", "parks", "landuse:cemetery"]).unwrap();
    /// assert!(f.matches("landcover", "wood") && f.matches("park", "nature_reserve"));
    /// ```
    pub fn parse<S: AsRef<str>>(items: &[S]) -> Result<Self, Error> {
        let mut rules: Vec<Rule> = Vec::new();
        for item in items {
            let item = item.as_ref().trim();
            let specs = PRESETS.iter().find(|p| p.0 == item).map_or(item, |p| p.1);
            for spec in specs.split_whitespace() {
                let r = Rule::parse(spec)?;
                match rules.iter_mut().find(|q| q.layer == r.layer) {
                    Some(q) => q.absorb(r),
                    None => rules.push(r),
                }
            }
        }
        Ok(Filter { rules, intermittent: false, tunnels: false })
    }

    pub fn matches(&self, layer: &str, class: &str) -> bool {
        self.keeps(layer, class, "")
    }

    /// Whether a feature of `layer` with this class and subclass passes.
    pub fn keeps(&self, layer: &str, class: &str, subclass: &str) -> bool {
        self.rules.iter().any(|r| r.keeps(layer, class, subclass))
    }

    /// Whether land is asked for (see [`LAND`]).
    pub fn land(&self) -> bool {
        self.rules.iter().any(|r| r.layer == LAND)
    }

    /// The tile layers these rules read.
    pub fn layers(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.rules {
            let l = if r.layer == LAND { "water" } else { r.layer.as_str() };
            if !out.iter().any(|o| o == l) {
                out.push(l.to_string());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_rules() {
        let f = Filter::parse(&["water", "lakes", "water:pond", "parks", "land"]).unwrap();
        assert!(f.matches("water", "ocean") && f.matches("water", "pond") && f.matches("waterway", "canal"));
        assert!(f.matches("park", "anything") && !f.matches("landcover", "wood"));
        assert!(f.land());
        assert_eq!(f.layers(), ["water", "waterway", "park"]);
        assert_eq!(Filter::parse(&["water"]).unwrap(), Filter::default());
    }

    #[test]
    fn names_pick_classes_or_subclasses() {
        let f = Filter::parse(&["landcover:park,wood", "buildings", "roads"]).unwrap();
        assert!(f.keeps("landcover", "grass", "park") && f.keeps("landcover", "wood", "forest"));
        assert!(!f.keeps("landcover", "grass", "garden") && !f.matches("landcover", "grass"));
        assert!(f.keeps("building", "", "") && f.keeps("transportation", "minor", "residential"));
        assert!(!f.keeps("transportation", "path", "footway"));
        assert_eq!(f.layers(), ["landcover", "building", "transportation"]);
        let lawns = Filter::parse(&["landcover:grass/grass"]).unwrap();
        assert!(lawns.keeps("landcover", "grass", "grass") && !lawns.keeps("landcover", "grass", "scrub"));
    }

    #[test]
    fn parks_are_the_protected_areas_but_the_historic_ones() {
        let f = Filter::parse(&["parks"]).unwrap();
        assert!(f.matches("park", "nature_reserve") && f.matches("park", "Naturschutzgebiet"));
        assert!(!f.matches("park", "historic") && !f.matches("park", "world_heritage_convention"));
        // Asked for by name, a class left out comes back; every class, all of them.
        assert!(Filter::parse(&["parks", "park:historic"]).unwrap().matches("park", "historic"));
        assert_eq!(Filter::parse(&["parks", "park:*"]).unwrap().rules, vec![Rule::new("park", &[])]);
        let both = Filter::parse(&["park:!a,!b", "park:!b,!c"]).unwrap();
        assert_eq!(both.rules, vec![Rule::all_but("park", &["b"])]);
        assert!(both.matches("park", "a") && !both.matches("park", "b"));
        assert!(Filter::parse(&["park:!"]).unwrap().matches("park", "anything"));
    }

    #[test]
    fn a_layer_with_every_class_absorbs_its_rules() {
        let f = Filter::parse(&["landcover:wood", "landcover:*", "landcover:ice"]).unwrap();
        assert_eq!(f.rules, vec![Rule::new("landcover", &[])]);
    }

    #[test]
    fn bad_names_say_what_is_allowed() {
        let e = Filter::parse(&["forrest"]).unwrap_err().to_string();
        assert!(e.contains("forest") && e.contains("layer:class"), "{e}");
        assert!(Filter::parse(&["landcover:"]).is_err());
        assert!(Filter::parse(&[":wood"]).is_err());
    }
}
