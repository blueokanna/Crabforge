use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::{
    courierust_h1::{self as h1, BodyLen},
    courierust_http::HeaderMap,
    courierust_io::{BufReader, SliceReader},
};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

pub async fn line(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(8192).read_until(b'\n', &mut data).await?;
    ensure!(data.ends_with(b"\r\n"), "incomplete HTTP line");
    Ok(data)
}
pub async fn headers(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<HeaderMap> {
    let mut block = Vec::new();
    loop {
        let data = line(reader).await?;
        block.extend_from_slice(&data);
        ensure!(block.len() <= 65536, "fixture headers too large");
        if data.len() == 2 {
            break;
        }
    }
    Ok(h1::read_headers(&mut BufReader::new(
        SliceReader::new(&block),
        block.len(),
    ))?)
}
pub fn chunks<R: AsyncBufRead + Unpin>(
    reader: R,
    framing: BodyLen,
) -> impl futures_util::Stream<Item = Result<Bytes>> {
    let left = match framing {
        BodyLen::Length(n) => n,
        BodyLen::None => usize::MAX,
        BodyLen::Chunked => 0,
    };
    futures_util::stream::try_unfold(
        (reader, left, false),
        move |(mut reader, mut left, started)| async move {
            if left == 0 {
                if framing != BodyLen::Chunked {
                    return Ok(None);
                }
                if started {
                    ensure!(
                        line(&mut reader).await? == b"\r\n",
                        "missing chunk terminator"
                    );
                }
                let header = line(&mut reader).await?;
                left = crabforge_io::stream::chunk_size(&header[..header.len() - 2])
                    .context("invalid fixture chunk size")?;
                if left == 0 {
                    headers(&mut reader).await?;
                    return Ok(None);
                }
            }
            let buf = reader.fill_buf().await?;
            if buf.is_empty() {
                ensure!(framing == BodyLen::None, "incomplete fixture body");
                return Ok(None);
            }
            let n = left.min(buf.len());
            let data = Bytes::copy_from_slice(&buf[..n]);
            reader.consume(n);
            Ok(Some((data, (reader, left - n, true))))
        },
    )
}
