/// 입력 스레드가 렌더 스레드로 보내는 동작.
/// 키 판정만 담고, 폴더를 바꾸는 일은 담지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// 목록에서 줄 이동. 음수는 위, 양수는 아래.
    Move(i32),
    Page(i32),
    Home,
    End,
    Open,
    /// 상위 폴더. 찾기 입력이 남아 있으면 글자를 지운다.
    Backspace,
    /// 왼쪽 화살표. 항상 상위 폴더.
    Parent,
    SwitchPanel {
        backward: bool,
    },
    Cancel,
    Function(u8),
    Type(char),
    /// `None`이면 지금 보고 있는 패널.
    Drives {
        panel: Option<usize>,
    },
    Refresh,
    Resize {
        height: u16,
    },
    Ignored,
}
