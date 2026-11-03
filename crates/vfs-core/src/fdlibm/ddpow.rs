//! Portable double-double power for the ordinary finite simulation envelope.
//! Extreme and ECMAScript special cases retain the pinned fdlibm implementation.
#[derive(Clone, Copy)]
struct Dd {
    hi: f64,
    lo: f64,
}
impl Dd {
    fn value(hi: f64) -> Self {
        Self { hi, lo: 0.0 }
    }
    fn sum(a: f64, b: f64) -> Self {
        let hi = a + b;
        let bb = hi - a;
        let lo = (a - (hi - bb)) + (b - bb);
        Self { hi, lo }
    }
    fn add(self, b: Self) -> Self {
        let s = Self::sum(self.hi, b.hi);
        let t = Self::sum(self.lo, b.lo);
        let u = Self::sum(s.hi, s.lo + t.hi);
        Self::sum(u.hi, u.lo + t.lo)
    }
    fn neg(self) -> Self {
        Self { hi: -self.hi, lo: -self.lo }
    }
    fn sub(self, b: Self) -> Self {
        self.add(b.neg())
    }
    fn mul(self, b: Self) -> Self {
        const SPLIT: f64 = 134217729.0;
        let product = self.hi * b.hi;
        let c = SPLIT * self.hi;
        let ah = c - (c - self.hi);
        let al = self.hi - ah;
        let d = SPLIT * b.hi;
        let bh = d - (d - b.hi);
        let bl = b.hi - bh;
        let error = ((ah * bh - product) + ah * bl + al * bh) + al * bl;
        let low = (error + self.hi * b.lo + self.lo * b.hi) + self.lo * b.lo;
        Self::sum(product, low)
    }
    fn div(self, b: Self) -> Self {
        let q1 = self.hi / b.hi;
        let r = self.sub(b.mul(Self::value(q1)));
        let q2 = r.hi / b.hi;
        let q = Self::sum(q1, q2);
        let r = self.sub(b.mul(q));
        q.add(Self::value((r.hi + r.lo) / b.hi))
    }
    fn scale(self, n: f64) -> Self {
        self.mul(Self::value(n))
    }
}
const LN2: Dd = Dd { hi: 6.93147180559945286227e-1, lo: 2.31904681384629955842e-17 };
fn logarithm(mut x: f64) -> Dd {
    let mut shift = 0;
    if x.to_bits() >> 52 == 0 {
        x *= 18014398509481984.0;
        shift -= 54;
    }
    let bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i32 - 1023 + shift;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023_u64 << 52));
    if m > 1.4142135623730951 {
        m *= 0.5;
        e += 1;
    }
    let z = Dd::value(m - 1.0).div(Dd::sum(m, 1.0));
    let z2 = z.mul(z);
    let mut term = z;
    let mut sum = z;
    for n in (3..=79).step_by(2) {
        term = term.mul(z2);
        sum = sum.add(term.div(Dd::value(f64::from(n))));
    }
    sum.scale(2.0).add(LN2.scale(f64::from(e)))
}
fn exponential(value: Dd) -> f64 {
    let k = super::floor(value.hi / LN2.hi + 0.5) as i32;
    let r = value.sub(LN2.scale(f64::from(k)));
    let mut term = Dd::value(1.0);
    let mut sum = term;
    for n in 1..=36 {
        term = term.mul(r).div(Dd::value(f64::from(n)));
        sum = sum.add(term);
    }
    if k <= -1022 {
        if k < -1076 {
            return 0.0;
        }
        let units = Dd { hi: super::scalbn(sum.hi, k + 1074), lo: super::scalbn(sum.lo, k + 1074) };
        let floor = super::floor(units.hi);
        let fraction = units.sub(Dd::value(floor));
        let above = fraction.hi > 0.5 || fraction.hi == 0.5 && fraction.lo > 0.0;
        let tie = fraction.hi == 0.5 && fraction.lo == 0.0;
        let integer = floor as u64 + u64::from(above || tie && (floor as u64 & 1) != 0);
        return f64::from_bits(integer);
    }
    super::scalbn(sum.hi + sum.lo, k)
}
pub fn pow(x: f64, y: f64) -> f64 {
    if !x.is_finite()
        || x == 0.0
        || !y.is_finite()
        || y == 0.0
        || y == 1.0
        || y == -1.0
        || y == 2.0
        || y == 0.5
        || super::fabs(y) > 1048576.0
    {
        return super::legacy_pow(x, y);
    }
    if x < 0.0 && super::trunc(y) != y {
        return super::legacy_pow(x, y);
    }
    let value = logarithm(super::fabs(x)).scale(y);
    if value.hi > 710.0 || value.hi < -750.0 {
        return super::legacy_pow(x, y);
    }
    let result = exponential(value);
    if x < 0.0 && (y as i64 & 1) != 0 { -result } else { result }
}
