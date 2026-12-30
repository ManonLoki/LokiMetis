//! 在交给 NSH 前检查文件完整性和展开预算。这里不解压或合成像素。

const MAX_SIDE: u16 = 4096;
const MAX_FRAMES: usize = 512;
const MAX_FRAME_PIXELS: usize = 128 * 1024 * 1024;

/// NSH 可播放损坏文件的有效前缀。接收端只接纳帧数匹配的完整文件。
pub(super) struct Header {
    pub size: (u32, u32),
    pub frames: usize,
    pub plays: u32,
    pub first_opaque: bool,
}

/// 跳过子块时只移动切片，不为扩展或像素数据分配新的缓冲。
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        self.0
            .split_off(..length)
            .ok_or_else(|| "GIF 数据截断".into())
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn blocks(&mut self) -> Result<(), String> {
        loop {
            let length = self.byte()?;
            if length == 0 {
                return Ok(());
            }
            self.take(usize::from(length))?;
        }
    }

    fn palette(&mut self, flags: u8) -> Result<bool, String> {
        if flags & 0x80 == 0 {
            return Ok(false);
        }
        self.take(6 << (flags & 7))?;
        Ok(true)
    }
}

/// 验证画布、每帧矩形与总处理像素，拒绝超限、截断和保留的处置方式。
pub(super) fn inspect(bytes: &[u8]) -> Result<Header, String> {
    let mut reader = Reader(bytes);
    if !matches!(reader.take(6)?, b"GIF87a" | b"GIF89a") {
        return Err("GIF 文件头无效".into());
    }
    let (width, height) = (reader.word()?, reader.word()?);
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return Err("GIF 画布尺寸超过限额".into());
    }
    let frame_limit = MAX_FRAMES.min(MAX_FRAME_PIXELS / usize::from(width) / usize::from(height));
    let flags = reader.take(3)?[0];
    let global = reader.palette(flags)?;
    let mut result = Header {
        size: (width.into(), height.into()),
        frames: 0,
        plays: 1,
        first_opaque: false,
    };
    let mut transparent = false;
    loop {
        match reader.byte()? {
            0x3b if result.frames > 0 => return Ok(result),
            0x21 => match reader.byte()? {
                0xf9 => {
                    let block = reader.take(6)?;
                    if block[0] != 4 || block[5] != 0 || (block[1] >> 2) & 7 > 3 {
                        return Err("GIF 图形控制块无效".into());
                    }
                    if result.frames == 0 {
                        transparent = block[1] & 1 != 0;
                    }
                }
                0xff => {
                    let length = reader.byte()?;
                    let name = reader.take(usize::from(length))?;
                    if matches!(name, b"NETSCAPE2.0" | b"ANIMEXTS1.0") {
                        if reader.take(2)? != [3, 1] {
                            return Err("GIF 循环扩展无效".into());
                        }
                        let repeats = reader.word()?;
                        result.plays = if repeats == 0 {
                            0
                        } else {
                            u32::from(repeats) + 1
                        };
                        if reader.byte()? != 0 {
                            return Err("GIF 循环扩展无效".into());
                        }
                    } else {
                        reader.blocks()?;
                    }
                }
                0x01 => return Err("不支持 GIF 文本图形扩展".into()),
                _ => reader.blocks()?,
            },
            0x2c => {
                result.frames += 1;
                if result.frames > frame_limit {
                    return Err("GIF 帧数或总像素超过限额".into());
                }
                let (x, y) = (reader.word()?, reader.word()?);
                let (w, h) = (reader.word()?, reader.word()?);
                if w == 0
                    || h == 0
                    || x.checked_add(w).is_none_or(|v| v > width)
                    || y.checked_add(h).is_none_or(|v| v > height)
                {
                    return Err("GIF 帧矩形越界".into());
                }
                if result.frames == 1 {
                    result.first_opaque = !transparent && (w, h) == (width, height);
                }
                let flags = reader.byte()?;
                if !reader.palette(flags)? && !global {
                    return Err("GIF 缺少调色板".into());
                }
                if !(2..=8).contains(&reader.byte()?) {
                    return Err("GIF 码宽无效".into());
                }
                reader.blocks()?;
            }
            _ => return Err("GIF 帧数据无效".into()),
        }
    }
}
