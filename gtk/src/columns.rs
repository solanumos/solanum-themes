use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::subclass::prelude::*;

pub const MOST: usize = 3;
const SIDES: [i32; MOST] = [256, 440, 648];
const WIDE: i32 = 216;
const LINE: i32 = 1;
const GAP: i32 = 20;

#[derive(Clone, PartialEq, Eq)]
pub struct Group {
    pub head: gtk::Widget,
    pub rows: Vec<gtk::Widget>,
    pub foot: Option<gtk::Widget>,
    pub first: usize,
    pub across: usize,
    pub deep: usize,
}

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    pub struct Columns {
        pub(super) across: Cell<usize>,
        pub(super) groups: RefCell<Vec<Group>>,
    }

    impl Default for Columns {
        fn default() -> Columns {
            Columns {
                across: Cell::new(MOST),
                groups: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Columns {
        const NAME: &'static str = "SolanumThemeColumns";
        type Type = super::Columns;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Columns {}

    impl LayoutManagerImpl for Columns {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, _: &gtk::Widget, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let size = match way {
                gtk::Orientation::Horizontal => side(self.across.get()) - LINE,
                _ => self.obj().spots().1,
            };
            (size, size, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, _: i32, _: i32) {
            for (child, spot) in self.obj().spots().0 {
                child.size_allocate(&turned(widget, width, spot), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Columns(ObjectSubclass<imp::Columns>) @extends gtk::LayoutManager;
}

type Spot = (gtk::Widget, [i32; 4]);

pub fn turned(widget: &gtk::Widget, width: i32, [x, y, wide, high]: [i32; 4]) -> gtk::Allocation {
    let left = match widget.direction() {
        gtk::TextDirection::Rtl => width - x - wide,
        _ => x,
    };
    gtk::Allocation::new(left, y, wide, high)
}

pub fn side(across: usize) -> i32 {
    SIDES[across.clamp(1, MOST) - 1]
}

fn tall(child: &gtk::Widget, wide: i32) -> i32 {
    child.measure(gtk::Orientation::Vertical, wide).1
}

impl Default for Columns {
    fn default() -> Columns {
        glib::Object::new()
    }
}

impl Columns {
    pub fn across(&self) -> usize {
        self.imp().across.get()
    }

    pub fn turn(&self, across: usize) {
        self.imp().across.set(across.clamp(1, MOST));
        self.layout_changed();
    }

    pub fn put(&self, groups: Vec<Group>) -> bool {
        let turned = *self.imp().groups.borrow() != groups;
        if turned {
            self.imp().groups.replace(groups);
            self.layout_changed();
        }
        turned
    }

    fn column(&self, at: usize) -> i32 {
        let across = self.across();
        if at + 1 < across {
            WIDE
        } else {
            side(across) - LINE - at as i32 * WIDE
        }
    }

    fn spots(&self) -> (Vec<Spot>, i32) {
        let mut spots = Vec::new();
        let mut tops = [0; MOST];
        for group in self.imp().groups.borrow().iter() {
            let columns = group.first..group.first + group.across;
            let above = tops[columns.clone()].iter().max().copied().unwrap_or(0);
            let top = above + if above > 0 { GAP } else { 0 };
            let left = group.first as i32 * WIDE;
            let whole = columns.clone().map(|at| self.column(at)).sum();
            let high = tall(&group.head, whole);
            spots.push((group.head.clone(), [left, top, whole, high]));
            let mut y = top + high;
            for line in 0..group.deep {
                let beside = columns.clone().filter_map(|at| {
                    let row = group.rows.get((at - group.first) * group.deep + line)?;
                    Some((row, at as i32 * WIDE, self.column(at)))
                });
                let beside: Vec<_> = beside.collect();
                let high = beside.iter().map(|(row, _, wide)| tall(row, *wide)).max();
                let high = high.unwrap_or(0);
                for (row, x, wide) in beside {
                    spots.push((row.clone(), [x, y, wide, high]));
                }
                y += high;
            }
            if let Some(foot) = &group.foot {
                let wide = self.column(group.first);
                let high = tall(foot, wide);
                spots.push((foot.clone(), [left, y, wide, high]));
                y += high;
            }
            tops[columns].fill(y);
        }
        (spots, tops.into_iter().max().unwrap_or(0))
    }
}
