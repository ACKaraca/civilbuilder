#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GeoReferenceError {
    EmptyHorizontalCrs,
    EmptyVerticalReference,
    EmptyTransformationPipeline,
    NonFiniteOrigin,
    InvalidGridScaleFactor,
    InvalidElevationFactor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HorizontalCrs {
    wkt2: String,
}

impl HorizontalCrs {
    pub fn new(wkt2: impl Into<String>) -> Result<Self, GeoReferenceError> {
        let wkt2 = wkt2.into();
        if wkt2.trim().is_empty() {
            return Err(GeoReferenceError::EmptyHorizontalCrs);
        }

        Ok(Self { wkt2 })
    }

    pub fn wkt2(&self) -> &str {
        &self.wkt2
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VerticalReference {
    definition: String,
}

impl VerticalReference {
    pub fn new(definition: impl Into<String>) -> Result<Self, GeoReferenceError> {
        let definition = definition.into();
        if definition.trim().is_empty() {
            return Err(GeoReferenceError::EmptyVerticalReference);
        }

        Ok(Self { definition })
    }

    pub fn definition(&self) -> &str {
        &self.definition
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransformationPipeline {
    definition: String,
}

impl TransformationPipeline {
    pub fn new(definition: impl Into<String>) -> Result<Self, GeoReferenceError> {
        let definition = definition.into();
        if definition.trim().is_empty() {
            return Err(GeoReferenceError::EmptyTransformationPipeline);
        }

        Ok(Self { definition })
    }

    pub fn definition(&self) -> &str {
        &self.definition
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalOrigin {
    easting: f64,
    northing: f64,
    elevation: f64,
}

impl LocalOrigin {
    pub fn new(easting: f64, northing: f64, elevation: f64) -> Result<Self, GeoReferenceError> {
        if !easting.is_finite() || !northing.is_finite() || !elevation.is_finite() {
            return Err(GeoReferenceError::NonFiniteOrigin);
        }

        Ok(Self {
            easting,
            northing,
            elevation,
        })
    }

    pub fn easting(&self) -> f64 {
        self.easting
    }

    pub fn northing(&self) -> f64 {
        self.northing
    }

    pub fn elevation(&self) -> f64 {
        self.elevation
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleSettings {
    grid_scale_factor: f64,
    elevation_factor: f64,
}

impl ScaleSettings {
    pub fn new(grid_scale_factor: f64, elevation_factor: f64) -> Result<Self, GeoReferenceError> {
        if !grid_scale_factor.is_finite() || grid_scale_factor <= 0.0 {
            return Err(GeoReferenceError::InvalidGridScaleFactor);
        }
        if !elevation_factor.is_finite() || elevation_factor <= 0.0 {
            return Err(GeoReferenceError::InvalidElevationFactor);
        }

        Ok(Self {
            grid_scale_factor,
            elevation_factor,
        })
    }

    pub fn grid_scale_factor(&self) -> f64 {
        self.grid_scale_factor
    }

    pub fn elevation_factor(&self) -> f64 {
        self.elevation_factor
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinearUnit {
    Meter,
    InternationalFoot,
    UsSurveyFoot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AngularUnit {
    DecimalDegrees,
    DegreesMinutesSeconds,
    Gradians,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayUnits {
    linear: LinearUnit,
    angular: AngularUnit,
}

impl DisplayUnits {
    pub fn new(linear: LinearUnit, angular: AngularUnit) -> Self {
        Self { linear, angular }
    }

    pub fn linear(&self) -> LinearUnit {
        self.linear
    }

    pub fn angular(&self) -> AngularUnit {
        self.angular
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoordinateReference {
    horizontal_crs: HorizontalCrs,
    vertical_reference: VerticalReference,
    transformation_pipeline: Option<TransformationPipeline>,
    local_origin: LocalOrigin,
    scale_settings: ScaleSettings,
    display_units: DisplayUnits,
}

impl CoordinateReference {
    pub fn new(
        horizontal_crs: HorizontalCrs,
        vertical_reference: VerticalReference,
        transformation_pipeline: Option<TransformationPipeline>,
        local_origin: LocalOrigin,
        scale_settings: ScaleSettings,
        display_units: DisplayUnits,
    ) -> Self {
        Self {
            horizontal_crs,
            vertical_reference,
            transformation_pipeline,
            local_origin,
            scale_settings,
            display_units,
        }
    }

    pub fn horizontal_crs(&self) -> &HorizontalCrs {
        &self.horizontal_crs
    }

    pub fn vertical_reference(&self) -> &VerticalReference {
        &self.vertical_reference
    }

    pub fn transformation_pipeline(&self) -> Option<&TransformationPipeline> {
        self.transformation_pipeline.as_ref()
    }

    pub fn local_origin(&self) -> LocalOrigin {
        self.local_origin
    }

    pub fn scale_settings(&self) -> ScaleSettings {
        self.scale_settings
    }

    pub fn display_units(&self) -> DisplayUnits {
        self.display_units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinate_reference_keeps_all_authored_values() {
        let horizontal_crs = HorizontalCrs::new("LOCAL_CS[\"test\"]").unwrap();
        let vertical_reference = VerticalReference::new("local-height").unwrap();
        let pipeline = TransformationPipeline::new("identity").unwrap();
        let origin = LocalOrigin::new(1_000.0, 2_000.0, 3.0).unwrap();
        let scale = ScaleSettings::new(0.999_6, 1.000_1).unwrap();
        let units = DisplayUnits::new(LinearUnit::InternationalFoot, AngularUnit::Gradians);

        let coordinate_reference = CoordinateReference::new(
            horizontal_crs,
            vertical_reference,
            Some(pipeline),
            origin,
            scale,
            units,
        );

        assert_eq!(
            coordinate_reference.horizontal_crs().wkt2(),
            "LOCAL_CS[\"test\"]"
        );
        assert_eq!(
            coordinate_reference.vertical_reference().definition(),
            "local-height"
        );
        assert_eq!(
            coordinate_reference
                .transformation_pipeline()
                .map(TransformationPipeline::definition),
            Some("identity")
        );
        assert_eq!(coordinate_reference.local_origin(), origin);
        assert_eq!(coordinate_reference.scale_settings(), scale);
        assert_eq!(coordinate_reference.display_units(), units);
    }

    #[test]
    fn metadata_rejects_empty_definitions() {
        assert_eq!(
            HorizontalCrs::new(" \t"),
            Err(GeoReferenceError::EmptyHorizontalCrs)
        );
        assert_eq!(
            VerticalReference::new(""),
            Err(GeoReferenceError::EmptyVerticalReference)
        );
        assert_eq!(
            TransformationPipeline::new(" "),
            Err(GeoReferenceError::EmptyTransformationPipeline)
        );
    }

    #[test]
    fn origin_rejects_non_finite_coordinates() {
        assert_eq!(
            LocalOrigin::new(0.0, f64::INFINITY, 0.0),
            Err(GeoReferenceError::NonFiniteOrigin)
        );
        assert_eq!(
            LocalOrigin::new(f64::NAN, 0.0, 0.0),
            Err(GeoReferenceError::NonFiniteOrigin)
        );
    }

    #[test]
    fn scale_settings_require_positive_finite_factors() {
        for invalid in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert_eq!(
                ScaleSettings::new(invalid, 1.0),
                Err(GeoReferenceError::InvalidGridScaleFactor)
            );
            assert_eq!(
                ScaleSettings::new(1.0, invalid),
                Err(GeoReferenceError::InvalidElevationFactor)
            );
        }
    }

    #[test]
    fn display_units_do_not_change_authored_origin() {
        let origin = LocalOrigin::new(10.0, 20.0, 30.0).unwrap();
        let units = DisplayUnits::new(LinearUnit::UsSurveyFoot, AngularUnit::DecimalDegrees);

        assert_eq!(origin.easting(), 10.0);
        assert_eq!(origin.northing(), 20.0);
        assert_eq!(origin.elevation(), 30.0);
        assert_eq!(units.linear(), LinearUnit::UsSurveyFoot);
    }
}
