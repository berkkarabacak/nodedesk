//! One batch on its way in. It reads the bytes of the stream as they come and cuts the records itself, because
//! `Reader::next` would keep records of up to 8 MiB in memory.
