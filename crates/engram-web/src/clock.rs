//! 지금 시각. 시험은 시각을 고정해 같은 화면을 다시 그린다(빌드 기능 없이 만들 때 넣는다).

use jiff::Timestamp;

#[derive(Clone, Copy, Debug)]
pub enum Clock {
    System,
    Fixed(Timestamp),
}

impl Clock {
    pub fn now(self) -> Timestamp {
        match self {
            Clock::System => Timestamp::now(),
            Clock::Fixed(t) => t,
        }
    }
}
